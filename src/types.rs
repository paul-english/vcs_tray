use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct Config {
    pub watch_dirs: Vec<PathBuf>,
    pub scan_interval_secs: u64,
    pub fetch_interval_secs: u64,
    pub enable_fetch: bool,
    pub ignore_dirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RepoInfo {
    pub path: PathBuf,
    pub display_name: String,
    pub branch: Option<String>,
    pub is_dirty: bool,
    pub dirty_count: usize,
    pub ahead: usize,
    pub behind: usize,
    pub unpushed_remotes: Vec<String>,
    pub has_remotes: bool,
    pub last_checked: Instant,
    pub error: Option<String>,
}

impl RepoInfo {
    pub fn needs_attention(&self) -> bool {
        self.is_dirty || self.ahead > 0 || self.behind > 0 || !self.unpushed_remotes.is_empty() || !self.has_remotes || self.error.is_some()
    }

    pub fn status_summary(&self) -> String {
        let mut parts = Vec::new();
        if self.is_dirty {
            parts.push(format!("{} dirty", self.dirty_count));
        }
        if self.ahead > 0 {
            parts.push(format!("↑{}", self.ahead));
        }
        if self.behind > 0 {
            parts.push(format!("↓{}", self.behind));
        }
        if !self.has_remotes {
            parts.push("no remotes".to_string());
        }
        if !self.unpushed_remotes.is_empty() {
            parts.push(format!("unpushed: {}", self.unpushed_remotes.join(", ")));
        }
        if let Some(ref err) = self.error {
            parts.push(format!("err: {err}"));
        }
        if parts.is_empty() {
            "clean".to_string()
        } else {
            parts.join(", ")
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScanResult {
    pub repos: Vec<RepoInfo>,
    pub scan_duration: std::time::Duration,
}

#[derive(Debug)]
pub enum AppMessage {
    FullScanComplete(ScanResult),
    RepoUpdated(RepoInfo),
}
