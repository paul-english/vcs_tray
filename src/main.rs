mod config;
mod git_status;
mod scanner;
mod tray;
mod types;
mod watcher;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use tray_icon::menu::MenuEvent;

#[cfg(target_os = "macos")]
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder};

use crate::types::{AppMessage, ScanResult};

#[cfg(target_os = "macos")]
pub enum TrayEvents {}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_secs()
        .init();

    let cfg = config::load_config();
    log::info!(
        "Watching {} directories, scan interval: {}s",
        cfg.watch_dirs.len(),
        cfg.scan_interval_secs
    );

    // Initialize platform-specific event systems
    #[cfg(target_os = "linux")]
    gtk::init().expect("Failed to initialize GTK");

    let (tx, rx) = mpsc::channel::<AppMessage>();

    // Spawn scanner thread
    let scan_cfg = cfg.clone();
    let scan_tx = tx.clone();
    std::thread::spawn(move || scanner_loop(scan_cfg, scan_tx));

    #[cfg(target_os = "macos")]
    {
        // On macOS, both the event loop and tray icon must run on the main thread
        run_macos_app(cfg, tx, rx);
    }

    #[cfg(not(target_os = "macos"))]
    {
        run_unix_app(cfg, tx, rx);
    }
}

#[cfg(target_os = "macos")]
fn run_macos_app(
    cfg: types::Config,
    tx: mpsc::Sender<AppMessage>,
    rx: mpsc::Receiver<AppMessage>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};

    // Create the event loop
    let mut event_loop: EventLoop<TrayEvents> = EventLoopBuilder::with_user_event().build();
    event_loop.set_activation_policy(ActivationPolicy::Prohibited);

    // Initialize tray app on main thread
    let mut tray_app = tray::TrayApp::new();
    let mut _watcher: Option<watcher::RepoWatcher> = None;
    let mut current_repos: Vec<types::RepoInfo> = Vec::new();

    let rescan_id = tray_app.rescan_menu_id().to_string();
    let quit_id = tray_app.quit_menu_id().to_string();

    // Wrap shared state in Rc for the event loop closure
    let cfg = Rc::new(cfg);
    let rx = Rc::new(RefCell::new(rx));
    let rescan_id = Rc::new(rescan_id);
    let quit_id = Rc::new(quit_id);

    event_loop.run(move |_event, _event_loop, control_flow| {
        // Set to Poll to keep the loop running and calling back
        *control_flow = ControlFlow::Poll;

        // Process the application loop logic on the main thread
        main_loop_iteration(
            &cfg,
            &tx,
            &rx.borrow(),
            &mut tray_app,
            &mut _watcher,
            &mut current_repos,
            &rescan_id,
            &quit_id,
        );
    });
}

#[cfg(not(target_os = "macos"))]
fn run_unix_app(cfg: types::Config, tx: mpsc::Sender<AppMessage>, rx: mpsc::Receiver<AppMessage>) {
    let mut tray_app = tray::TrayApp::new();
    let mut _watcher: Option<watcher::RepoWatcher> = None;
    let mut current_repos: Vec<types::RepoInfo> = Vec::new();

    let rescan_id = tray_app.rescan_menu_id().to_string();
    let quit_id = tray_app.quit_menu_id().to_string();

    loop {
        // Pump platform-specific events
        #[cfg(target_os = "linux")]
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }
        // Windows handles events internally through tray-icon/muda

        main_loop_iteration(
            &cfg,
            &tx,
            &rx,
            &mut tray_app,
            &mut _watcher,
            &mut current_repos,
            &rescan_id,
            &quit_id,
        );

        std::thread::sleep(Duration::from_millis(50));
    }
}

fn main_loop_iteration(
    cfg: &types::Config,
    tx: &mpsc::Sender<AppMessage>,
    rx: &mpsc::Receiver<AppMessage>,
    tray_app: &mut tray::TrayApp,
    _watcher: &mut Option<watcher::RepoWatcher>,
    current_repos: &mut Vec<types::RepoInfo>,
    rescan_id: &str,
    quit_id: &str,
) {
    // Check for scan results
    while let Ok(msg) = rx.try_recv() {
        match msg {
            AppMessage::FullScanComplete(result) => {
                log::info!(
                    "Scan complete: {} repos in {:.1}s",
                    result.repos.len(),
                    result.scan_duration.as_secs_f64()
                );

                // Set up watcher for discovered repos
                let paths: Vec<_> = result.repos.iter().map(|r| r.path.clone()).collect();
                *_watcher = watcher::RepoWatcher::new(&paths, tx.clone());

                *current_repos = result.repos;
                tray_app.rebuild_menu(current_repos);
            }
            AppMessage::RepoUpdated(info) => {
                log::debug!("Repo updated: {} - {}", info.display_name, info.status_summary());
                // Update the repo in our list and rebuild menu
                if let Some(pos) = current_repos.iter().position(|r| r.path == info.path) {
                    current_repos[pos] = info;
                } else {
                    current_repos.push(info);
                }
                tray_app.rebuild_menu(current_repos);
            }
        }
    }

    // Check for menu events
    if let Ok(event) = MenuEvent::receiver().try_recv() {
        let id = &event.id.0;
        if id == quit_id {
            log::info!("Quit requested");
            #[cfg(not(target_os = "macos"))]
            std::process::exit(0);
            // On macOS, the event loop will naturally exit when the app terminates
        } else if id == rescan_id {
            log::info!("Manual rescan requested");
            let rescan_cfg = cfg.clone();
            let rescan_tx = tx.clone();
            std::thread::spawn(move || {
                let result = do_scan(&rescan_cfg);
                let _ = rescan_tx.send(AppMessage::FullScanComplete(result));
            });
        } else if let Some(repo_path) = tray_app.repo_for_menu_id(id) {
            log::info!("Opening terminal at {}", repo_path.display());
            let opener = {
                #[cfg(target_os = "macos")]
                {"open"}
                #[cfg(target_os = "linux")]
                {"xdg-open"}
                #[cfg(target_os = "windows")]
                {"explorer"}
                #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
                {"open"}
            };
            let _ = std::process::Command::new(opener).arg(repo_path).spawn();
        }
    }
}

fn scanner_loop(cfg: types::Config, tx: mpsc::Sender<AppMessage>) {
    let mut last_fetch = Instant::now();

    loop {
        let result = do_scan(&cfg);

        // Optionally fetch
        if cfg.enable_fetch
            && last_fetch.elapsed() >= Duration::from_secs(cfg.fetch_interval_secs)
        {
            log::info!("Running git fetch on all repos...");
            for repo in &result.repos {
                if let Err(e) = git_status::fetch_repo(&repo.path) {
                    log::debug!("Fetch failed for {}: {}", repo.display_name, e);
                }
            }
            last_fetch = Instant::now();

            // Re-check status after fetch
            let result = do_scan(&cfg);
            let _ = tx.send(AppMessage::FullScanComplete(result));
        } else {
            let _ = tx.send(AppMessage::FullScanComplete(result));
        }

        std::thread::sleep(Duration::from_secs(cfg.scan_interval_secs));
    }
}

fn do_scan(cfg: &types::Config) -> ScanResult {
    let start = Instant::now();
    let paths = scanner::discover_repos(cfg);
    log::info!("Found {} repos", paths.len());

    let repos: Vec<_> = paths
        .iter()
        .map(|p| git_status::check_repo(p))
        .collect();

    ScanResult {
        repos,
        scan_duration: start.elapsed(),
    }
}
