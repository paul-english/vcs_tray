mod config;
mod git_status;
mod scanner;
mod tray;
mod types;
mod watcher;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use tray_icon::menu::MenuEvent;

use crate::types::{AppMessage, ScanResult};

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

    // GTK must be initialized before creating the tray icon on Linux
    gtk::init().expect("Failed to initialize GTK");

    let (tx, rx) = mpsc::channel::<AppMessage>();

    let mut tray_app = tray::TrayApp::new();

    // Spawn scanner thread
    let scan_cfg = cfg.clone();
    let scan_tx = tx.clone();
    std::thread::spawn(move || scanner_loop(scan_cfg, scan_tx));

    // Track watcher so it isn't dropped
    let mut _watcher: Option<watcher::RepoWatcher> = None;

    // Maintain repo state so individual updates can be applied
    let mut current_repos: Vec<types::RepoInfo> = Vec::new();

    let rescan_id = tray_app.rescan_menu_id().to_string();
    let quit_id = tray_app.quit_menu_id().to_string();

    loop {
        // Pump GTK events
        while gtk::events_pending() {
            gtk::main_iteration_do(false);
        }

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
                    _watcher = watcher::RepoWatcher::new(&paths, tx.clone());

                    current_repos = result.repos;
                    tray_app.rebuild_menu(&current_repos);
                }
                AppMessage::RepoUpdated(info) => {
                    log::debug!("Repo updated: {} - {}", info.display_name, info.status_summary());
                    // Update the repo in our list and rebuild menu
                    if let Some(pos) = current_repos.iter().position(|r| r.path == info.path) {
                        current_repos[pos] = info;
                    } else {
                        current_repos.push(info);
                    }
                    tray_app.rebuild_menu(&current_repos);
                }
            }
        }

        // Check for menu events
        if let Ok(event) = MenuEvent::receiver().try_recv() {
            let id = &event.id.0;
            if id == &quit_id {
                log::info!("Quit requested");
                break;
            } else if id == &rescan_id {
                log::info!("Manual rescan requested");
                let rescan_cfg = cfg.clone();
                let rescan_tx = tx.clone();
                std::thread::spawn(move || {
                    let result = do_scan(&rescan_cfg);
                    let _ = rescan_tx.send(AppMessage::FullScanComplete(result));
                });
            } else if let Some(repo_path) = tray_app.repo_for_menu_id(id) {
                log::info!("Opening terminal at {}", repo_path.display());
                let _ = std::process::Command::new("xdg-open")
                    .arg(repo_path)
                    .spawn();
            }
        }

        std::thread::sleep(Duration::from_millis(50));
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
