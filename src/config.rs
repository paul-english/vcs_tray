use std::path::PathBuf;

use serde::Deserialize;

use crate::types::Config;

const DEFAULT_IGNORE_DIRS: &[&str] = &[
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    "target",
    "vendor",
    "dist",
    "build",
    ".tox",
    ".mypy_cache",
    ".cache",
    ".cargo",
    ".rustup",
    ".npm",
    ".nvm",
    "site-packages",
    ".gradle",
    ".m2",
    ".local",
    ".steam",
    ".mozilla",
    ".thunderbird",
    "snap",
    ".wine",
    "Games",
];

#[derive(Deserialize)]
struct ConfigFile {
    general: Option<GeneralSection>,
    watch: Option<Vec<WatchEntry>>,
    ignore: Option<IgnoreSection>,
}

#[derive(Deserialize)]
struct GeneralSection {
    scan_interval_secs: Option<u64>,
    fetch_interval_secs: Option<u64>,
    enable_fetch: Option<bool>,
}

#[derive(Deserialize)]
struct WatchEntry {
    path: String,
}

#[derive(Deserialize)]
struct IgnoreSection {
    dirs: Option<Vec<String>>,
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if path == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(path)
}

pub fn load_config() -> Config {
    let config_path = dirs::config_dir()
        .map(|d| d.join("vcs_tray").join("config.toml"));

    if let Some(path) = config_path {
        if let Ok(contents) = std::fs::read_to_string(&path) {
            if let Ok(cf) = toml::from_str::<ConfigFile>(&contents) {
                return config_from_file(cf);
            } else {
                log::warn!("Failed to parse config at {}, using defaults", path.display());
            }
        }
    }

    default_config()
}

fn config_from_file(cf: ConfigFile) -> Config {
    let general = cf.general.unwrap_or(GeneralSection {
        scan_interval_secs: None,
        fetch_interval_secs: None,
        enable_fetch: None,
    });

    let watch_dirs = cf
        .watch
        .unwrap_or_default()
        .into_iter()
        .map(|w| expand_tilde(&w.path))
        .collect::<Vec<_>>();

    let watch_dirs = if watch_dirs.is_empty() {
        default_watch_dirs()
    } else {
        watch_dirs
    };

    let ignore_dirs = cf
        .ignore
        .and_then(|i| i.dirs)
        .unwrap_or_else(default_ignore_dirs);

    Config {
        watch_dirs,
        scan_interval_secs: general.scan_interval_secs.unwrap_or(300),
        fetch_interval_secs: general.fetch_interval_secs.unwrap_or(1800),
        enable_fetch: general.enable_fetch.unwrap_or(false),
        ignore_dirs,
    }
}

fn default_config() -> Config {
    Config {
        watch_dirs: default_watch_dirs(),
        scan_interval_secs: 300,
        fetch_interval_secs: 1800,
        enable_fetch: false,
        ignore_dirs: default_ignore_dirs(),
    }
}

fn default_watch_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = dirs::home_dir() {
        let src = home.join("src");
        if src.is_dir() {
            dirs.push(src);
        }
    }
    if dirs.is_empty() {
        if let Some(home) = dirs::home_dir() {
            dirs.push(home);
        }
    }
    dirs
}

fn default_ignore_dirs() -> Vec<String> {
    DEFAULT_IGNORE_DIRS.iter().map(|s| s.to_string()).collect()
}
