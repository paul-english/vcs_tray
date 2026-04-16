use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::git_status;
use crate::types::AppMessage;

const DEBOUNCE_SECS: u64 = 2;

pub struct RepoWatcher {
    _watcher: RecommendedWatcher,
}

impl RepoWatcher {
    pub fn new(repo_paths: &[PathBuf], tx: Sender<AppMessage>) -> Option<Self> {
        let debounce_map: HashMap<PathBuf, Instant> = HashMap::new();
        let debounce = std::sync::Arc::new(std::sync::Mutex::new(debounce_map));
        let repo_lookup = build_repo_lookup(repo_paths);

        let debounce_clone = debounce.clone();
        let tx_clone = tx.clone();

        let watcher = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            let event = match res {
                Ok(e) => e,
                Err(_) => return,
            };

            for path in &event.paths {
                if let Some(repo_path) = find_repo_for_path(path, &repo_lookup) {
                    let mut map = debounce_clone.lock().unwrap();
                    let now = Instant::now();

                    if let Some(last) = map.get(&repo_path) {
                        if now.duration_since(*last) < Duration::from_secs(DEBOUNCE_SECS) {
                            continue;
                        }
                    }

                    map.insert(repo_path.clone(), now);
                    drop(map);

                    let info = git_status::check_repo(&repo_path);
                    let _ = tx_clone.send(AppMessage::RepoUpdated(info));
                }
            }
        });

        match watcher {
            Ok(mut w) => {
                for repo_path in repo_paths {
                    // Watch .git directory for index/ref changes
                    let git_dir = repo_path.join(".git");
                    if git_dir.is_dir() {
                        let _ = w.watch(&git_dir, RecursiveMode::Recursive);
                    }
                    // Also watch the working tree non-recursively for top-level changes
                    let _ = w.watch(repo_path, RecursiveMode::NonRecursive);
                }
                Some(RepoWatcher { _watcher: w })
            }
            Err(e) => {
                log::error!("Failed to create file watcher: {e}");
                None
            }
        }
    }
}

fn build_repo_lookup(repo_paths: &[PathBuf]) -> Vec<PathBuf> {
    repo_paths.to_vec()
}

fn find_repo_for_path(changed_path: &std::path::Path, repos: &[PathBuf]) -> Option<PathBuf> {
    for repo in repos {
        if changed_path.starts_with(repo) {
            return Some(repo.clone());
        }
    }
    None
}
