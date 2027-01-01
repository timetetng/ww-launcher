use std::fs;

use serde_json::{Value, json};

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, load_settings, pack_json, require_yes, save_settings, wallpaper_status_json,
};
use super::super::types::{CliError, Global, PackCmd, WallpaperCmd};
use crate::model::AppSettings;
use crate::ops;
use crate::wallpaper;

pub(crate) fn configure_custom_wallpaper(
    global: &Global,
    path: &str,
    kind: Option<String>,
) -> Result<Value, CliError> {
    configure_custom_wallpaper_at(global, path, kind, None)
}

fn configure_custom_wallpaper_at(
    global: &Global,
    path: &str,
    kind: Option<String>,
    index: Option<usize>,
) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let kind = match kind {
        Some(kind) => kind,
        None => {
            let resolved = wallpaper::resolve_user_path(path);
            let canonical = fs::canonicalize(&resolved)
                .map_err(|_| CliError::runtime("找不到选择的图片或目录。"))?;
            if canonical.is_dir() {
                "directory".to_string()
            } else {
                "file".to_string()
            }
        }
    };
    let (mut next, images) =
        ops::prepare_custom_wallpaper(&settings, &kind, path).map_err(CliError::runtime)?;
    let selected = match index {
        Some(index) => Some(images.get(index).ok_or_else(|| {
            CliError::usage(format!(
                "壁纸索引超出范围：{index}（可用 {} 项）",
                images.len()
            ))
        })?),
        None => images.first(),
    };
    if let Some(image) = selected {
        next.wallpaper = Some(format!("custom:{}", image.path.display()));
    }
    save_settings(global, &next)?;
    Ok(json!({
        "source": next.wallpaper_source,
        "selected_key": next.wallpaper,
        "kind": next.custom_wallpaper_kind,
        "path": next.custom_wallpaper_path,
        "image_count": images.len(),
        "images": images.iter().map(|image| image.name.clone()).collect::<Vec<_>>(),
    }))
}

fn select_wallpaper_key(
    global: &Global,
    mut settings: AppSettings,
    pack: &wallpaper::WallpaperPackStatus,
    key: &str,
) -> Result<Value, CliError> {
    if key.starts_with("custom:") {
        if !ops::custom_wallpaper_keys(&settings)
            .iter()
            .any(|candidate| candidate == key)
        {
            return Err(CliError::usage(format!(
                "无效或当前不可用的自定义壁纸：{key}（可使用 wallpaper status 查看 available_keys）"
            )));
        }
        settings.wallpaper_source = "custom".into();
    } else {
        let official = ops::available_wallpaper_keys(pack);
        if !official.iter().any(|candidate| candidate == key) {
            return Err(CliError::usage(format!(
                "无效或当前不可用的壁纸 key：{key}（可使用 wallpaper status 查看 available_keys）"
            )));
        }
        settings.wallpaper_source = "official".into();
    }
    settings.wallpaper = Some(key.to_string());
    save_settings(global, &settings)?;
    Ok(json!({
        "source": settings.wallpaper_source,
        "selected_key": key,
    }))
}

pub(crate) fn wallpaper_direct_path(key: &str) -> Option<String> {
    if matches!(key, "night" | "jade" | "amber") || key.starts_with("pack:") {
        return None;
    }
    let candidate = key.strip_prefix("custom:").unwrap_or(key).trim();
    if candidate.is_empty() {
        return None;
    }
    let resolved = wallpaper::resolve_user_path(candidate);
    let meta = fs::metadata(resolved).ok()?;
    (meta.is_file() || meta.is_dir()).then(|| candidate.to_string())
}

fn wallpaper_path_argument(key: &str) -> Option<&str> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(path) = trimmed.strip_prefix("custom:") {
        return Some(path);
    }
    let path = std::path::Path::new(trimmed);
    (path.is_absolute()
        || trimmed == "~"
        || trimmed.starts_with("~/")
        || trimmed.starts_with("./")
        || trimmed.starts_with("../"))
    .then_some(trimmed)
}

pub(crate) fn execute_wallpaper(
    global: &Global,
    command: WallpaperCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        WallpaperCmd::Status => Ok(wallpaper_status_json(global, &load_settings(global))),
        WallpaperCmd::Set { path, kind } => configure_custom_wallpaper(global, &path, kind),
        WallpaperCmd::Use { key, index } => {
            let settings = load_settings(global);
            let pack = wallpaper::status_at(&global.wallpaper_dir());
            let available = ops::available_wallpaper_keys_for(&settings, &pack);
            if let Some(index) = index {
                if let Some(key) = key {
                    if !key.starts_with("custom:") {
                        return Err(CliError::usage(
                            "wallpaper use 的 --index 只能单独使用或与 custom:<路径> 一起使用",
                        ));
                    }
                    let path = key.strip_prefix("custom:").unwrap_or_default();
                    return configure_custom_wallpaper_at(global, path, None, Some(index));
                }
                let key = available.get(index).cloned().ok_or_else(|| {
                    CliError::usage(format!(
                        "壁纸索引超出范围：{index}（可用 {} 项）",
                        available.len()
                    ))
                })?;
                return select_wallpaper_key(global, settings, &pack, &key);
            }
            let Some(key) = key else {
                return Err(CliError::usage(
                    "wallpaper use 需要壁纸 key 或 --index N（二选一）",
                ));
            };
            if available.iter().any(|candidate| candidate == &key) {
                return select_wallpaper_key(global, settings, &pack, &key);
            }
            if let Some(path) = wallpaper_direct_path(&key) {
                return configure_custom_wallpaper(global, &path, None);
            }
            if let Some(path) = wallpaper_path_argument(&key) {
                return configure_custom_wallpaper(global, path, None);
            }
            select_wallpaper_key(global, settings, &pack, &key)
        }
        WallpaperCmd::Source { source } => {
            let mut settings = load_settings(global);
            if source == "custom" && ops::custom_wallpaper_keys(&settings).is_empty() {
                return Err(CliError::runtime(
                    "还没有可用的自定义背景，请先使用 wallpaper set 设置本地图片或目录",
                ));
            }
            settings.wallpaper_source = source;
            let pack = wallpaper::status_at(&global.wallpaper_dir());
            let keys = ops::available_wallpaper_keys_for(&settings, &pack);
            settings.wallpaper = keys.first().cloned();
            save_settings(global, &settings)?;
            Ok(wallpaper_status_json(global, &settings))
        }
        WallpaperCmd::Remove { yes } => {
            require_yes(yes, "移除自定义壁纸设置")?;
            let mut settings = load_settings(global);
            ops::clear_custom_wallpaper(&mut settings);
            save_settings(global, &settings)?;
            Ok(wallpaper_status_json(global, &settings))
        }
        WallpaperCmd::Pack(PackCmd::Status) => {
            Ok(pack_json(&wallpaper::status_at(&global.wallpaper_dir())))
        }
        WallpaperCmd::Pack(PackCmd::Install) => {
            let token = CancelToken::new();
            let result = wallpaper::fetch_pack_at(
                &global.wallpaper_dir(),
                token.flag().as_ref(),
                |progress| {
                    io.progress(
                        0,
                        Some("wallpaper"),
                        &progress.file,
                        progress.completed_bytes as f64,
                        Some(progress.total_bytes as f64),
                        None,
                        "updated",
                    );
                },
                |level, message| io.log(level, &message),
            )
            .map_err(CliError::runtime)?;
            Ok(pack_json(&result))
        }
        WallpaperCmd::Pack(PackCmd::Remove { yes }) => {
            require_yes(yes, "移除官方壁纸包")?;
            let result =
                wallpaper::remove_pack_at(&global.wallpaper_dir()).map_err(CliError::runtime)?;
            Ok(pack_json(&result))
        }
    }
}
