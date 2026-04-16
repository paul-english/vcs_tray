use std::collections::HashSet;
use std::path::PathBuf;

use walkdir::WalkDir;

use crate::types::Config;

pub fn discover_repos(config: &Config) -> Vec<PathBuf> {
    let ignore_set: HashSet<&str> = config.ignore_dirs.iter().map(|s| s.as_str()).collect();
    let mut repos = Vec::new();

    for watch_dir in &config.watch_dirs {
        log::info!("Scanning {} for git repos...", watch_dir.display());

        let walker = WalkDir::new(watch_dir)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                let name = entry.file_name().to_string_lossy();
                // Don't descend into ignored directories
                if entry.file_type().is_dir() && ignore_set.contains(name.as_ref()) {
                    return false;
                }
                // Don't descend into .git directories (we check for their existence, not contents)
                if entry.file_type().is_dir() && name == ".git" {
                    return false;
                }
                true
            });

        for entry in walker.flatten() {
            if entry.file_type().is_dir() {
                let git_dir = entry.path().join(".git");
                if git_dir.is_dir() {
                    repos.push(entry.into_path());
                }
            }
        }
    }

    repos.sort();
    repos.dedup();
    repos
}
