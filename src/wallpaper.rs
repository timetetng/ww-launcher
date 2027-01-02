use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::paths::settings_path;
use crate::theme::ThemeColors;

const CATALOG_JSON: &str = include_str!("../assets/wallpaper-pack.catalog.json");
const USER_AGENT: &str = "ww-launcher-personal-wallpaper-fetch/0.1";
const FILE_TIMEOUT: Duration = Duration::from_secs(180);
pub const SUPPORTED_EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "webp", "gif", "bmp"];

#[cfg(target_os = "linux")]
const PICK_SCRIPT: &str = r#"
import os
import sys

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

kind = sys.argv[1]
default_title = {
    "directory": "选择壁纸目录",
    "gacha": "选择抽卡记录文件",
}.get(kind, "选择壁纸图片")
title = sys.argv[2] if len(sys.argv) > 2 and sys.argv[2] else default_title
action = (
    Gtk.FileChooserAction.SELECT_FOLDER
    if kind == "directory"
    else Gtk.FileChooserAction.OPEN
)
dialog = Gtk.FileChooserDialog(title=title, action=action)
dialog.add_buttons(
    "取消", Gtk.ResponseType.CANCEL, "选择", Gtk.ResponseType.ACCEPT
)
if kind == "file":
    image_filter = Gtk.FileFilter()
    image_filter.set_name("图片文件")
    for pattern in (
        "*.jpg", "*.jpeg", "*.png", "*.webp", "*.gif", "*.bmp",
        "*.JPG", "*.JPEG", "*.PNG", "*.WEBP", "*.GIF", "*.BMP",
    ):
        image_filter.add_pattern(pattern)
    dialog.add_filter(image_filter)
elif kind == "gacha":
    data_filter = Gtk.FileFilter()
    data_filter.set_name("抽卡记录（json / gz / zip）")
    for pattern in ("*.json", "*.gz", "*.zip", "*.JSON", "*.GZ", "*.ZIP"):
        data_filter.add_pattern(pattern)
    dialog.add_filter(data_filter)
home = os.path.expanduser("~")
candidates = (
    (os.path.join(home, "Downloads"), os.path.join(home, "Documents"), home)
    if kind == "gacha"
    else (os.path.join(home, "Pictures"), home)
)
for candidate in candidates:
    if os.path.isdir(candidate):
        dialog.set_current_folder(candidate)
        break
response = dialog.run()
path = dialog.get_filename() if response == Gtk.ResponseType.ACCEPT else ""
dialog.destroy()
sys.stdout.write(path or "")
"#;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogItem {
    order: u32,
    id: String,
    title: String,
    tab: String,
    file: String,
    source_url: String,
    width: u32,
    height: u32,
    bytes: u64,
    sha256: String,
    position: String,
    theme: Value,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct WallpaperPackItem {
    pub order: u32,
    pub id: String,
    pub title: String,
    pub tab: String,
    pub file: String,
    pub source_url: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub sha256: String,
    pub position: String,
    pub accent: [u8; 3],
    pub theme: Option<ThemeColors>,
    pub path: PathBuf,
    pub installed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct WallpaperPackStatus {
    pub dir: PathBuf,
    pub items: Vec<WallpaperPackItem>,
    pub installed_count: usize,
    pub total_count: usize,
    pub complete: bool,
    pub total_bytes: u64,
    pub installed_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct WallpaperProgress {
    pub file: String,
    pub index: usize,
    pub count: usize,
    pub completed_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug)]
pub struct CustomImage {
    pub path: PathBuf,
    pub name: String,
}

pub fn pack_dir_for_settings(settings_path: &Path) -> PathBuf {
    settings_path
        .parent()
        .map(|parent| parent.join("wallpapers"))
        .unwrap_or_else(|| PathBuf::from("wallpapers"))
}

pub fn pack_dir() -> PathBuf {
    pack_dir_for_settings(&settings_path())
}

fn catalog() -> Vec<CatalogItem> {
    serde_json::from_str(CATALOG_JSON).unwrap_or_default()
}

fn parse_hex(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()?,
        u8::from_str_radix(&hex[2..4], 16).ok()?,
        u8::from_str_radix(&hex[4..6], 16).ok()?,
    ])
}

fn parse_rgb_list(text: &str) -> Option<[u8; 3]> {
    let channels: Vec<u8> = text
        .split(',')
        .filter_map(|part| part.trim().parse::<u8>().ok())
        .collect();
    (channels.len() == 3).then(|| [channels[0], channels[1], channels[2]])
}

fn catalog_theme(theme: &Value) -> Option<ThemeColors> {
    let field = |key: &str| theme.get(key).and_then(Value::as_str);
    let hex = |key: &str| field(key).and_then(parse_hex);
    let rgb = |key: &str| field(key).and_then(parse_rgb_list);
    let ink = hex("ink")?;
    let ink1 = hex("ink1")?;
    let ink2 = hex("ink2")?;
    let ink3 = hex("ink3")?;
    Some(ThemeColors {
        ink,
        ink1,
        ink2,
        ink3,
        panel: rgb("panelRgb").unwrap_or(ink1),
        panel_strong: rgb("panelStrongRgb").unwrap_or(ink2),
        accent: hex("accent")?,
        accent_bright: hex("accentBright")?,
        accent_ink: hex("accentInk")?,
        mist: hex("mist")?,
        mist2: hex("mist2")?,
        mist3: hex("mist3")?,
        gold: hex("gold")?,
        coral: hex("coral")?,
    })
}

fn catalog_accent(theme: &Value) -> [u8; 3] {
    if let Some(text) = theme.get("accentRgb").and_then(Value::as_str) {
        let channels: Vec<u8> = text
            .split(',')
            .filter_map(|part| part.trim().parse::<u8>().ok())
            .collect();
        if channels.len() == 3 {
            return [channels[0], channels[1], channels[2]];
        }
    }
    if let Some(hex) = theme
        .get("accent")
        .and_then(Value::as_str)
        .and_then(|value| value.strip_prefix('#'))
        && hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return [r, g, b];
    }
    [0x7f, 0xe0, 0xe6]
}

#[cfg(target_os = "linux")]
fn sha256_file(path: &Path) -> Option<String> {
    let output = Command::new("sha256sum").arg(path).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let hash = text.split_whitespace().next()?;
    (hash.len() == 64).then(|| hash.to_ascii_lowercase())
}

#[cfg(not(target_os = "linux"))]
fn sha256_file(path: &Path) -> Option<String> {
    use sha2::{Digest, Sha256};

    let bytes = fs::read(path).ok()?;
    let digest = Sha256::digest(&bytes);
    Some(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn is_valid(path: &Path, item: &CatalogItem) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != item.bytes {
        return false;
    }
    sha256_file(path)
        .map(|digest| digest.eq_ignore_ascii_case(&item.sha256))
        .unwrap_or(false)
}

pub fn status() -> WallpaperPackStatus {
    status_at(&pack_dir())
}

pub fn status_at(dir: &Path) -> WallpaperPackStatus {
    let items = catalog();
    let dir = dir.to_path_buf();
    let mut rows = Vec::with_capacity(items.len());
    let mut installed_count = 0usize;
    let mut total_bytes = 0u64;
    let mut installed_bytes = 0u64;
    for item in &items {
        let path = dir.join(&item.file);
        let installed = is_valid(&path, item);
        total_bytes += item.bytes;
        if installed {
            installed_count += 1;
            installed_bytes += item.bytes;
        }
        rows.push(WallpaperPackItem {
            order: item.order,
            id: item.id.clone(),
            title: item.title.clone(),
            tab: item.tab.clone(),
            file: item.file.clone(),
            source_url: item.source_url.clone(),
            width: item.width,
            height: item.height,
            bytes: item.bytes,
            sha256: item.sha256.clone(),
            position: item.position.clone(),
            accent: catalog_accent(&item.theme),
            theme: catalog_theme(&item.theme),
            path,
            installed,
        });
    }
    rows.sort_by_key(|item| item.order);
    WallpaperPackStatus {
        complete: !rows.is_empty() && installed_count == rows.len(),
        total_count: rows.len(),
        installed_count,
        total_bytes,
        installed_bytes,
        dir,
        items: rows,
    }
}

fn make_progress(
    file: &str,
    index: usize,
    count: usize,
    completed_bytes: u64,
    total_bytes: u64,
) -> WallpaperProgress {
    WallpaperProgress {
        file: file.to_string(),
        index,
        count,
        completed_bytes,
        total_bytes,
    }
}

fn download_one(
    cancel: &AtomicBool,
    item: &CatalogItem,
    target: &Path,
    base_bytes: u64,
    total_bytes: u64,
    index: usize,
    count: usize,
    on_progress: &mut impl FnMut(WallpaperProgress),
) -> Result<(), String> {
    let part = target.with_file_name(format!("{}.part", item.file));
    let _ = fs::remove_file(&part);
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut child = Command::new(curl)
        .args([
            "-L",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "20",
            "--max-time",
            "180",
            "-A",
            USER_AGENT,
            "-o",
        ])
        .arg(&part)
        .arg(&item.source_url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动下载程序：{error}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&part);
                return Err(format!("无法读取下载进程状态：{error}"));
            }
        }
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err("已取消".to_string());
        }
        if started.elapsed() > FILE_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err("下载超时".to_string());
        }
        let partial = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
        on_progress(make_progress(
            &item.file,
            index,
            count,
            base_bytes.saturating_add(partial),
            total_bytes,
        ));
        thread::sleep(Duration::from_millis(150));
    };
    if cancel.load(Ordering::SeqCst) {
        let _ = fs::remove_file(&part);
        return Err("已取消".to_string());
    }
    if !status.success() {
        let mut detail = String::new();
        if let Some(mut stderr) = child.stderr.take() {
            let _ = stderr.read_to_string(&mut detail);
        }
        let _ = fs::remove_file(&part);
        let detail = detail.trim().to_string();
        let detail = if detail.is_empty() {
            format!("退出码 {}", status.code().unwrap_or(-1))
        } else {
            detail
        };
        return Err(format!("{}：{}", item.file, detail));
    }
    if !is_valid(&part, item) {
        let _ = fs::remove_file(&part);
        return Err(format!("{} 大小或 SHA-256 与清单不符", item.file));
    }
    crate::fsutil::replace_file(&part, target).map_err(|error| {
        let _ = fs::remove_file(&part);
        format!("无法保存 {}：{error}", item.file)
    })
}

pub fn fetch_pack(
    cancel: &AtomicBool,
    on_progress: impl FnMut(WallpaperProgress),
    log: impl FnMut(&'static str, String),
) -> Result<WallpaperPackStatus, String> {
    fetch_pack_at(&pack_dir(), cancel, on_progress, log)
}

pub fn fetch_pack_at(
    dir: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(WallpaperProgress),
    mut log: impl FnMut(&'static str, String),
) -> Result<WallpaperPackStatus, String> {
    let items = catalog();
    if items.is_empty() {
        return Err("壁纸清单为空。".to_string());
    }
    let dir = dir.to_path_buf();
    fs::create_dir_all(&dir).map_err(|error| format!("无法创建壁纸目录：{error}"))?;
    let total_bytes: u64 = items.iter().map(|item| item.bytes).sum();
    let count = items.len();
    let mut completed_bytes = 0u64;
    log(
        "info",
        "[开始] 正在拉取官方壁纸包（仅本机个人使用）…".to_string(),
    );
    for (index, item) in items.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            log("warning", "[提示] 已取消拉取官方壁纸包。".to_string());
            return Err("已取消".to_string());
        }
        let target = dir.join(&item.file);
        let position = index + 1;
        if is_valid(&target, item) {
            completed_bytes += item.bytes;
            continue;
        }
        log(
            "info",
            format!("[提示] 下载壁纸 {position}/{count}：{}", item.title),
        );
        on_progress(make_progress(
            &item.file,
            position,
            count,
            completed_bytes,
            total_bytes,
        ));
        if let Err(error) = download_one(
            cancel,
            item,
            &target,
            completed_bytes,
            total_bytes,
            position,
            count,
            &mut on_progress,
        ) {
            if error == "已取消" || cancel.load(Ordering::SeqCst) {
                log("warning", "[提示] 已取消拉取官方壁纸包。".to_string());
                return Err("已取消".to_string());
            }
            log("error", format!("[错误] 下载 {} 失败：{error}", item.file));
            return Err(format!("下载 {} 失败：{error}", item.file));
        }
        completed_bytes += item.bytes;
        on_progress(make_progress(
            &item.file,
            position,
            count,
            completed_bytes,
            total_bytes,
        ));
    }
    on_progress(make_progress("", count, count, total_bytes, total_bytes));
    log(
        "success",
        format!("[完成] 官方壁纸包已就绪（{count} 张，校验通过）。"),
    );
    Ok(status_at(&dir))
}

pub fn remove_pack() -> Result<WallpaperPackStatus, String> {
    remove_pack_at(&pack_dir())
}

pub fn remove_pack_at(dir: &Path) -> Result<WallpaperPackStatus, String> {
    let mut first_error: Option<String> = None;
    if dir.is_dir() {
        for item in catalog() {
            for path in [
                dir.join(&item.file),
                dir.join(format!("{}.part", item.file)),
            ] {
                if path.is_file()
                    && let Err(error) = fs::remove_file(&path)
                {
                    first_error.get_or_insert_with(|| format!("{error}"));
                }
            }
        }
    }
    if let Some(error) = first_error {
        return Err(format!("删除壁纸文件失败：{error}"));
    }
    Ok(status_at(dir))
}

fn is_supported_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&ext.as_str())
}

fn image_entry(path: &Path) -> Option<CustomImage> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || !is_supported_extension(path) {
        return None;
    }
    Some(CustomImage {
        path: path.to_path_buf(),
        name: path.file_name()?.to_string_lossy().into_owned(),
    })
}

fn collect_directory(path: &Path) -> Vec<CustomImage> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    let mut images: Vec<CustomImage> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| image_entry(&entry.path()))
        .collect();
    images.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    images
}

pub fn collect_custom_images(kind: Option<&str>, path: Option<&str>) -> Vec<CustomImage> {
    let (Some(kind), Some(raw)) = (kind, path) else {
        return Vec::new();
    };
    let path = PathBuf::from(raw);
    match kind {
        "file" => image_entry(&path).into_iter().collect(),
        "directory" => collect_directory(&path),
        _ => Vec::new(),
    }
}

pub fn validate_custom(kind: &str, path: &Path) -> Result<Vec<CustomImage>, String> {
    match kind {
        "file" => {
            if !path.is_file() {
                return Err("所选图片不存在。".to_string());
            }
            if !is_supported_extension(path) {
                return Err("只支持 jpg / jpeg / png / webp / gif / bmp 图片。".to_string());
            }
            Ok(image_entry(path).into_iter().collect())
        }
        "directory" => {
            if !path.is_dir() {
                return Err("所选路径不是文件夹。".to_string());
            }
            let images = collect_directory(path);
            if images.is_empty() {
                return Err(
                    "所选目录里没有支持的图片（jpg / jpeg / png / webp / gif / bmp，只读取这一层）。"
                        .to_string(),
                );
            }
            Ok(images)
        }
        _ => Err("未知的自定义背景类型。".to_string()),
    }
}

pub fn resolve_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        return crate::paths::home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
        && let Some(home) = crate::paths::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

pub fn pick_dialog(kind: &str) -> Result<Option<PathBuf>, String> {
    pick_dialog_with_title(kind, "")
}

#[cfg(target_os = "linux")]
pub fn pick_dialog_with_title(kind: &str, title: &str) -> Result<Option<PathBuf>, String> {
    let output = Command::new("python3")
        .args(["-c", PICK_SCRIPT, kind, title])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|error| format!("无法启动文件选择器：{error}"))?;
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("文件选择器退出码 {}", output.status.code().unwrap_or(-1))
        } else {
            detail
        });
    }
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    Ok((!path.is_empty()).then(|| PathBuf::from(path)))
}

#[cfg(not(target_os = "linux"))]
pub fn pick_dialog_with_title(_kind: &str, _title: &str) -> Result<Option<PathBuf>, String> {
    Err("当前平台暂不支持图形文件选择器，请直接输入路径".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_is_ordered() {
        let items = catalog();
        assert_eq!(items.len(), 23);
        assert!(
            items
                .iter()
                .all(|item| item.bytes > 0 && item.sha256.len() == 64)
        );
        let mut orders: Vec<u32> = items.iter().map(|item| item.order).collect();
        orders.sort_unstable();
        assert_eq!(orders, (1..=23).collect::<Vec<u32>>());
    }

    #[test]
    fn catalog_theme_matches_tauri_panel_rgb() {
        let item = catalog()
            .into_iter()
            .find(|item| item.id == "02-suoming")
            .expect("suoming item");
        let theme = catalog_theme(&item.theme).expect("suoming theme");
        assert_eq!(theme.ink1, [0x16, 0x09, 0x09]);
        assert_eq!(theme.panel, [31, 12, 12]);
        assert_eq!(theme.panel_strong, [41, 16, 16]);
        assert_eq!(theme.accent, [0xe7, 0x83, 0x83]);
        assert_eq!(theme.accent_bright, [0xf0, 0xc1, 0xc1]);
    }

    #[test]
    fn sha256_matches_a_known_value() {
        let path =
            std::env::temp_dir().join(format!("ww-launcher-sha-test-{}.txt", std::process::id()));
        fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn pack_operations_follow_explicit_directory() {
        let base = std::env::temp_dir().join(format!(
            "ww-launcher-wallpaper-pack-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();

        assert_eq!(
            pack_dir_for_settings(Path::new("/tmp/other/settings.json")),
            PathBuf::from("/tmp/other/wallpapers")
        );
        let dir = base.join("wallpapers");
        fs::create_dir_all(&dir).unwrap();
        let first_file = catalog()[0].file.clone();
        fs::write(dir.join(&first_file), b"x").unwrap();

        let status = status_at(&dir);
        assert_eq!(status.dir, dir);
        assert_eq!(status.installed_count, 0);

        let removed = remove_pack_at(&dir).unwrap();
        assert_eq!(removed.dir, dir);
        assert!(!dir.join(&first_file).exists());

        let custom_dir = base.join("custom-pack");
        let cancelled = AtomicBool::new(true);
        let error = fetch_pack_at(&custom_dir, &cancelled, |_| {}, |_, _| {}).unwrap_err();
        assert_eq!(error, "已取消");
        assert!(custom_dir.is_dir());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn directory_scan_filters_and_sorts() {
        let dir =
            std::env::temp_dir().join(format!("ww-launcher-wallpaper-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("nested")).unwrap();
        fs::write(dir.join("b.PNG"), b"b").unwrap();
        fs::write(dir.join("a.jpg"), b"a").unwrap();
        fs::write(dir.join("note.txt"), b"n").unwrap();
        fs::write(dir.join("nested").join("c.png"), b"c").unwrap();
        let images = collect_custom_images(Some("directory"), Some(&dir.to_string_lossy()));
        let names: Vec<&str> = images.iter().map(|image| image.name.as_str()).collect();
        assert_eq!(names, vec!["a.jpg", "b.PNG"]);
        let _ = fs::remove_dir_all(&dir);
    }
}
