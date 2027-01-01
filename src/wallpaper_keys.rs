//! 官方壁纸包与自定义壁纸组成的可用壁纸 key 池。

use crate::wallpaper::{self, WallpaperPackItem, WallpaperPackStatus};

pub const BUILTIN_WALLPAPER_KEYS: [&str; 3] = ["night", "jade", "amber"];

pub fn installed_wallpaper_pack_items(
    pack: &WallpaperPackStatus,
) -> Option<Vec<&WallpaperPackItem>> {
    if pack.installed_count > 0 {
        let mut items: Vec<&WallpaperPackItem> =
            pack.items.iter().filter(|item| item.installed).collect();
        items.sort_by_key(|item| item.order);
        Some(items)
    } else {
        None
    }
}

pub fn available_wallpaper_keys(pack: &WallpaperPackStatus) -> Vec<String> {
    match installed_wallpaper_pack_items(pack) {
        Some(items) => items
            .into_iter()
            .map(|item| format!("pack:{}", item.id))
            .collect(),
        None => BUILTIN_WALLPAPER_KEYS
            .iter()
            .map(|key| (*key).to_string())
            .collect(),
    }
}

pub fn custom_wallpaper_keys(kind: Option<&str>, path: Option<&str>) -> Vec<String> {
    wallpaper::collect_custom_images(kind, path)
        .into_iter()
        .map(|image| format!("custom:{}", image.path.display()))
        .collect()
}

pub fn source_wallpaper_keys(
    source: &str,
    custom_kind: Option<&str>,
    custom_path: Option<&str>,
    pack: &WallpaperPackStatus,
) -> Vec<String> {
    if source == "custom" {
        custom_wallpaper_keys(custom_kind, custom_path)
    } else {
        available_wallpaper_keys(pack)
    }
}

pub fn available_wallpaper_keys_for(
    source: &str,
    custom_kind: Option<&str>,
    custom_path: Option<&str>,
    pack: &WallpaperPackStatus,
) -> Vec<String> {
    let official = available_wallpaper_keys(pack);
    let custom = custom_wallpaper_keys(custom_kind, custom_path);
    let mut keys = Vec::new();
    let (first, second) = if source == "custom" && !custom.is_empty() {
        (custom, official)
    } else {
        (official, custom)
    };
    for key in first.into_iter().chain(second) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}
