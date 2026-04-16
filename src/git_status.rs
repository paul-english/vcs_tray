use std::path::Path;
use std::time::Instant;

use git2::{BranchType, Repository, StatusOptions};

use crate::types::RepoInfo;

pub fn check_repo(path: &Path) -> RepoInfo {
    let display_name = make_display_name(path);

    let repo = match Repository::open(path) {
        Ok(r) => r,
        Err(e) => {
            return RepoInfo {
                path: path.to_path_buf(),
                display_name,
                branch: None,
                is_dirty: false,
                dirty_count: 0,
                ahead: 0,
                behind: 0,
                unpushed_remotes: Vec::new(),
                has_remotes: false,
                last_checked: Instant::now(),
                error: Some(e.message().to_string()),
            };
        }
    };

    let branch = get_branch_name(&repo);
    let (is_dirty, dirty_count) = get_dirty_status(&repo);
    let (ahead, behind) = get_ahead_behind(&repo);
    let unpushed_remotes = get_unpushed_remotes(&repo);
    let has_remotes = repo.remotes().map(|r| !r.is_empty()).unwrap_or(false);

    RepoInfo {
        path: path.to_path_buf(),
        display_name,
        branch,
        is_dirty,
        dirty_count,
        ahead,
        behind,
        unpushed_remotes,
        has_remotes,
        last_checked: Instant::now(),
        error: None,
    }
}

fn get_branch_name(repo: &Repository) -> Option<String> {
    if let Ok(head) = repo.head() {
        if head.is_branch() {
            return head.shorthand().map(|s| s.to_string());
        }
        // Detached HEAD — show short hash
        head.target()
            .map(|oid| format!("{:.7}", oid))
    } else {
        None
    }
}

fn get_dirty_status(repo: &Repository) -> (bool, usize) {
    let mut opts = StatusOptions::new();
    opts.include_untracked(true)
        .exclude_submodules(true)
        .recurse_untracked_dirs(false);

    match repo.statuses(Some(&mut opts)) {
        Ok(statuses) => {
            let count = statuses.len();
            (count > 0, count)
        }
        Err(e) => {
            log::warn!("Failed to get status for {}: {}", repo.path().display(), e);
            (false, 0)
        }
    }
}

fn get_ahead_behind(repo: &Repository) -> (usize, usize) {
    let head = match repo.head() {
        Ok(h) => h,
        Err(_) => return (0, 0),
    };

    if !head.is_branch() {
        return (0, 0);
    }

    let branch_name = match head.shorthand() {
        Some(name) => name.to_string(),
        None => return (0, 0),
    };

    let branch = match repo.find_branch(&branch_name, BranchType::Local) {
        Ok(b) => b,
        Err(_) => return (0, 0),
    };

    let upstream = match branch.upstream() {
        Ok(u) => u,
        Err(_) => return (0, 0), // No upstream configured
    };

    let local_oid = match head.target() {
        Some(oid) => oid,
        None => return (0, 0),
    };

    let upstream_oid = match upstream.get().target() {
        Some(oid) => oid,
        None => return (0, 0),
    };

    repo.graph_ahead_behind(local_oid, upstream_oid)
        .unwrap_or((0, 0))
}

/// Returns the names of remotes where the current branch exists but is behind the local branch.
fn get_unpushed_remotes(repo: &Repository) -> Vec<String> {
    let head = match repo.head() {
        Ok(h) => h,
        Err(_) => return Vec::new(),
    };

    if !head.is_branch() {
        return Vec::new();
    }

    let branch_name = match head.shorthand() {
        Some(name) => name.to_string(),
        None => return Vec::new(),
    };

    let local_oid = match head.target() {
        Some(oid) => oid,
        None => return Vec::new(),
    };

    let remotes = match repo.remotes() {
        Ok(r) => r,
        Err(_) => return Vec::new(),
    };

    // Find the upstream remote name so we can skip it (already covered by ahead/behind)
    let upstream_remote = repo
        .find_branch(&branch_name, BranchType::Local)
        .ok()
        .and_then(|b| b.upstream().ok())
        .and_then(|u| {
            u.name()
                .ok()
                .flatten()
                .and_then(|full| full.split('/').next().map(|s| s.to_string()))
        });

    let mut unpushed = Vec::new();

    for remote_name in remotes.iter().flatten() {
        // Skip the upstream remote — its status is already shown via ahead/behind
        if upstream_remote.as_deref() == Some(remote_name) {
            continue;
        }

        let refname = format!("refs/remotes/{remote_name}/{branch_name}");
        if let Ok(remote_ref) = repo.find_reference(&refname) {
            if let Some(remote_oid) = remote_ref.target() {
                if let Ok((ahead, _)) = repo.graph_ahead_behind(local_oid, remote_oid) {
                    if ahead > 0 {
                        unpushed.push(remote_name.to_string());
                    }
                }
            }
        }
        // If the remote doesn't have this branch at all, we don't flag it —
        // it may be intentional (e.g. a fork that only tracks certain branches).
    }

    unpushed
}

fn make_display_name(path: &Path) -> String {
    let components: Vec<_> = path
        .components()
        .filter_map(|c| {
            if let std::path::Component::Normal(s) = c {
                Some(s.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect();

    if components.len() >= 2 {
        format!(
            "{}/{}",
            components[components.len() - 2],
            components[components.len() - 1]
        )
    } else if let Some(last) = components.last() {
        last.clone()
    } else {
        path.display().to_string()
    }
}

pub fn fetch_repo(path: &Path) -> Result<(), String> {
    let repo = Repository::open(path).map_err(|e| e.message().to_string())?;

    let remotes = repo.remotes().map_err(|e| e.message().to_string())?;
    let remote_name = remotes.get(0).unwrap_or("origin");

    let mut remote = repo
        .find_remote(remote_name)
        .map_err(|e| e.message().to_string())?;

    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.credentials(|_url, username_from_url, allowed_types| {
        if allowed_types.contains(git2::CredentialType::SSH_KEY) {
            git2::Cred::ssh_key_from_agent(username_from_url.unwrap_or("git"))
        } else {
            Err(git2::Error::from_str("unsupported credential type"))
        }
    });

    let mut fetch_options = git2::FetchOptions::new();
    fetch_options.remote_callbacks(callbacks);

    remote
        .fetch(&[] as &[&str], Some(&mut fetch_options), None)
        .map_err(|e| e.message().to_string())
}
