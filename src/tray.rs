use std::collections::HashMap;
use std::path::PathBuf;

use tray_icon::menu::{Menu, MenuItem, MenuId, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::types::RepoInfo;

pub struct TrayApp {
    _tray_icon: TrayIcon,
    menu: Menu,
    item_map: HashMap<String, PathBuf>,
    rescan_id: MenuId,
    quit_id: MenuId,
}

impl TrayApp {
    pub fn new() -> Self {
        let menu = Menu::new();
        let status_item = MenuItem::new("Scanning...", false, None);
        let rescan_item = MenuItem::new("Rescan Now", true, None);
        let quit_item = MenuItem::new("Quit", true, None);

        let rescan_id = rescan_item.id().clone();
        let quit_id = quit_item.id().clone();

        let _ = menu.append(&status_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&rescan_item);
        let _ = menu.append(&quit_item);

        let icon = make_icon(&[128, 128, 128]); // gray while scanning

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("vcs_tray - scanning...")
            .with_icon(icon)
            .build()
            .expect("Failed to create tray icon");
        log::debug!("Built the tray_icon");

        TrayApp {
            _tray_icon: tray_icon,
            menu,
            item_map: HashMap::new(),
            rescan_id,
            quit_id,
        }
    }

    pub fn rebuild_menu(&mut self, repos: &[RepoInfo]) {
        self.item_map.clear();

        // Clear the menu entirely and rebuild
        while self.menu.remove_at(0).is_some() {}

        let mut dirty_count = 0;
        let mut sync_count = 0;
        let mut clean_count = 0;

        let mut unsynced_items = Vec::new();
        let clean_submenu = Submenu::new("Clean", true);

        for repo in repos {
            let label = format_repo_label(repo);
            let item = MenuItem::new(&label, true, None);
            self.item_map
                .insert(item.id().0.clone(), repo.path.clone());

            if repo.is_dirty {
                dirty_count += 1;
                unsynced_items.push(item);
            } else if repo.ahead > 0 || repo.behind > 0 || !repo.unpushed_remotes.is_empty() {
                sync_count += 1;
                unsynced_items.push(item);
            } else {
                let _ = clean_submenu.append(&item);
                clean_count += 1;
            }
        }

        let needs_attention = dirty_count + sync_count;
        let status_text = if needs_attention > 0 {
            format!("{needs_attention} repo(s) need attention")
        } else {
            format!("All {clean_count} repos clean")
        };

        // Build the menu: status, separator, unsynced repos, separator, clean submenu, separator, rescan, quit
        let status_item = MenuItem::new(&status_text, false, None);
        let _ = self.menu.append(&status_item);
        let _ = self.menu.append(&PredefinedMenuItem::separator());

        for item in &unsynced_items {
            let _ = self.menu.append(item);
        }

        if !unsynced_items.is_empty() && clean_count > 0 {
            let _ = self.menu.append(&PredefinedMenuItem::separator());
        }

        if clean_count > 0 {
            clean_submenu.set_text(&format!("Clean ({clean_count})"));
            let _ = self.menu.append(&clean_submenu);
        }

        let _ = self.menu.append(&PredefinedMenuItem::separator());
        let rescan_item = MenuItem::with_id(self.rescan_id.clone(), "Rescan Now", true, None);
        let quit_item = MenuItem::with_id(self.quit_id.clone(), "Quit", true, None);
        let _ = self.menu.append(&rescan_item);
        let _ = self.menu.append(&quit_item);

        // Update icon color
        let icon = if dirty_count > 0 {
            make_icon(&[220, 50, 50]) // red
        } else if sync_count > 0 {
            make_icon(&[220, 180, 30]) // yellow
        } else {
            make_icon(&[50, 180, 50]) // green
        };
        let _ = self._tray_icon.set_icon(Some(icon));
        let _ = self._tray_icon.set_tooltip(Some(&status_text));
    }

    pub fn rescan_menu_id(&self) -> &str {
        &self.rescan_id.0
    }

    pub fn quit_menu_id(&self) -> &str {
        &self.quit_id.0
    }

    pub fn repo_for_menu_id(&self, id: &str) -> Option<&PathBuf> {
        self.item_map.get(id)
    }
}

fn format_repo_label(repo: &RepoInfo) -> String {
    let name = repo.display_name.replace('_', "__");
    let branch = repo
        .branch
        .as_deref()
        .unwrap_or("(detached)");

    if let Some(ref err) = repo.error {
        return format!("{name} [{branch}] - error: {err}");
    }

    let status = repo.status_summary();
    format!("{name} [{branch}] - {status}")
}

fn make_icon(rgb: &[u8; 3]) -> Icon {
    let size = 32u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let center = size as f64 / 2.0;
    let radius = center - 2.0;

    for y in 0..size {
        for x in 0..size {
            let dx = x as f64 - center;
            let dy = y as f64 - center;
            let dist = (dx * dx + dy * dy).sqrt();

            if dist <= radius {
                rgba.push(rgb[0]);
                rgba.push(rgb[1]);
                rgba.push(rgb[2]);
                rgba.push(255);
            } else if dist <= radius + 1.0 {
                // Anti-aliased edge
                let alpha = ((radius + 1.0 - dist) * 255.0) as u8;
                rgba.push(rgb[0]);
                rgba.push(rgb[1]);
                rgba.push(rgb[2]);
                rgba.push(alpha);
            } else {
                rgba.push(0);
                rgba.push(0);
                rgba.push(0);
                rgba.push(0);
            }
        }
    }

    Icon::from_rgba(rgba, size, size).expect("Failed to create icon")
}
