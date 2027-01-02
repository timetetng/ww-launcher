use std::cell::Cell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Hsla, SharedString, Window, rgba};
use serde_json::Value;
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};
use ww_launcher::managed;

pub use crate::logging::LogTone;
pub use crate::progress::ProgressView;

use crate::logging::{clock_time, game_log_is_noise, game_log_key, log_tone};
use crate::model::{
    APPLY_POLICY_IMMEDIATE, APPLY_POLICY_WAIT, AppSettings, ConfigSnapshot, LogLookup, RealStatus,
    ResourceTier, UpdateCheck, friendly_error,
};
use crate::motion;
use crate::onboarding_state::OnboardingState;
use crate::runtime::{self, SetupOptions};
use crate::theme::{
    Palette, builtin_theme, extract_palette, fallback_palette, palette_from_rgb,
    palette_from_theme, parse_hex_color,
};
use crate::transfer::{self, DownloadCheckpoint, TransferProgress, UpdatePlan};
use crate::wallpaper;

pub const SANS: &str = "Noto Sans CJK SC";
pub const DATA_FONT: &str = "JetBrainsMono NF";

static FONTS: OnceLock<RwLock<(SharedString, SharedString)>> = OnceLock::new();

fn font_slot() -> &'static RwLock<(SharedString, SharedString)> {
    FONTS.get_or_init(|| RwLock::new((SharedString::from(SANS), SharedString::from(DATA_FONT))))
}

pub fn sync_fonts(settings: &AppSettings) {
    let ui = if settings.ui_font.trim().is_empty() {
        SANS.to_string()
    } else {
        settings.ui_font.clone()
    };
    let data = if settings.data_font.trim().is_empty() {
        DATA_FONT.to_string()
    } else {
        settings.data_font.clone()
    };
    if let Ok(mut slot) = font_slot().write() {
        *slot = (SharedString::from(ui), SharedString::from(data));
    }
}

pub fn ui_font() -> SharedString {
    font_slot()
        .read()
        .map(|slot| slot.0.clone())
        .unwrap_or_else(|_| SharedString::from(SANS))
}

pub fn data_font() -> SharedString {
    font_slot()
        .read()
        .map(|slot| slot.1.clone())
        .unwrap_or_else(|_| SharedString::from(DATA_FONT))
}

static BLUR_FAILURES: OnceLock<std::sync::Mutex<HashSet<u64>>> = OnceLock::new();

fn blur_failures() -> &'static std::sync::Mutex<HashSet<u64>> {
    BLUR_FAILURES.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

fn remember_blur_failure(key: u64) {
    if let Ok(mut failures) = blur_failures().lock() {
        failures.insert(key);
    }
}

pub fn blurred_wallpaper_path(path: &Path, sigma: u8) -> Option<PathBuf> {
    if sigma == 0 {
        return Some(path.to_path_buf());
    }
    let cache_base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cache")
        });
    let cache_dir = cache_base.join("ww-launcher").join("blur");
    let meta = fs::metadata(path).ok();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    sigma.hash(&mut hasher);
    if let Some(meta) = &meta {
        meta.len().hash(&mut hasher);
        meta.modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|time| time.as_secs())
            .hash(&mut hasher);
    }
    let cache_key = hasher.finish();
    if blur_failures()
        .lock()
        .map(|failures| failures.contains(&cache_key))
        .unwrap_or(false)
    {
        return None;
    }
    let target = cache_dir.join(format!("{cache_key:016x}.png"));
    if target.exists() {
        return Some(target);
    }
    if fs::create_dir_all(&cache_dir).is_err() {
        remember_blur_failure(cache_key);
        return None;
    }
    let image = match image::open(path) {
        Ok(image) => image,
        Err(_) => {
            remember_blur_failure(cache_key);
            return None;
        }
    };
    let resized = if image.width() > 1920 || image.height() > 1080 {
        image.thumbnail(1920, 1080)
    } else {
        image
    };
    let blurred = image::imageops::blur(&resized.to_rgba8(), sigma as f32);
    if image::DynamicImage::ImageRgba8(blurred)
        .save(&target)
        .is_err()
    {
        remember_blur_failure(cache_key);
        return None;
    }
    Some(target)
}
const BACKEND_POLL_INTERVAL: Duration = Duration::from_millis(80);
const WAVE_INTERVAL: Duration = Duration::from_millis(40);
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(300);
const TOAST_DURATION: Duration = Duration::from_millis(3200);
const ACTIVITY_LINGER: Duration = Duration::from_millis(2800);
pub const TIER_LABELS: [(&str, &str); 3] = [("SD", "流畅"), ("HD", "高清"), ("UHD", "极致")];

mod background;
mod confirm;
mod game_actions;
mod kurobbs_login_actions;
mod messages;
mod settings_actions;
mod state;
mod types;
mod ui_state;
mod update_actions;
mod wallpaper_actions;

pub(crate) use kurobbs_login_actions::open_kurobbs_login_url;
pub use types::*;

fn manifest_asset_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn asset_root_for_exe(exe: &Path, manifest_root: &Path) -> PathBuf {
    if let Some(prefix) = exe.parent().and_then(Path::parent) {
        let installed = prefix.join("share/ww-launcher/assets");
        if installed.is_dir() {
            return installed;
        }
    }
    if manifest_root.is_dir() {
        return manifest_root.to_path_buf();
    }
    exe.parent()
        .and_then(Path::parent)
        .map(|prefix| prefix.join("share/ww-launcher/assets"))
        .unwrap_or_else(|| manifest_root.to_path_buf())
}

pub fn asset(relative: &str) -> PathBuf {
    let manifest = manifest_asset_root();
    let root = std::env::current_exe()
        .map(|exe| asset_root_for_exe(&exe, &manifest))
        .unwrap_or_else(|_| manifest.clone());
    root.join(relative)
}

fn shuffle(order: &mut [usize]) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    for i in (1..order.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn prefers_installed_assets_next_to_prefix() {
        let dir = std::env::temp_dir().join(format!(
            "ww-launcher-assets-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let exe = dir.join("usr/bin/ww-launcher");
        let installed = dir.join("usr/share/ww-launcher/assets");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::create_dir_all(installed.join("wallpapers")).unwrap();
        fs::write(installed.join("wallpapers/night.png"), b"png").unwrap();
        assert_eq!(asset_root_for_exe(&exe, &manifest_asset_root()), installed);
        fs::remove_dir_all(&dir).unwrap();
    }
}
