use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use ww_launcher::managed;

use super::super::support::{
    checkpoint_path, load_settings, resolve_optional_game_dir, runtime_json, spawn_backend,
};
use super::super::types::{CliError, Global};
use crate::release;
use crate::runtime;
use crate::wallpaper;

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn executable_in_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| is_executable_file(&dir.join(name)))
}

pub(crate) fn execute_doctor(global: &Global) -> Result<Value, CliError> {
    let mut data = execute_backend_doctor(global)?;
    let settings = load_settings(global);
    let game_dir = data
        .get("game_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let display = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("DISPLAY").filter(|value| !value.is_empty()))
        .map(|value| value.to_string_lossy().into_owned());
    data["environment"] = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "display": display,
        "session": std::env::var("XDG_SESSION_TYPE").ok(),
    });
    data["tools"] = json!({
        "curl": executable_in_path("curl"),
        "tar": executable_in_path("tar"),
        "sha512sum": executable_in_path("sha512sum"),
        "sha256sum": executable_in_path("sha256sum"),
        "xdg-open": executable_in_path("xdg-open"),
        "python3": executable_in_path("python3"),
        "uv": executable_in_path("uv"),
    });
    data["runtime"] = runtime_json(&runtime::status(&settings, game_dir.as_deref()));
    Ok(data)
}

pub(crate) fn execute_backend_doctor(global: &Global) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let program = managed::resolve_ww_program();
    let is_managed = managed::is_managed(Path::new(&program));
    let spawned = spawn_backend();
    let (stderr_tail, backend_error, game_dir) = match &spawned {
        Ok(client) => {
            let tail = client.stderr_tail();
            let dir = resolve_optional_game_dir(&settings, global, Some(client));
            (tail, Value::Null, dir)
        }
        Err(error) => (
            String::new(),
            json!(error.message),
            resolve_optional_game_dir(&settings, global, None),
        ),
    };
    let settings_path = global.settings_path();
    let wallpaper_dir = wallpaper::pack_dir_for_settings(&settings_path);
    Ok(json!({
        "program": program,
        "is_managed": is_managed,
        "backend_dir": managed::backend_dir().display().to_string(),
        "managed_ww": managed::managed_ww().display().to_string(),
        "managed_uv": managed::managed_uv().display().to_string(),
        "stderr_tail": stderr_tail,
        "backend_error": backend_error,
        "config_path": settings_path.display().to_string(),
        "config_dir": settings_path.parent().map(|path| path.display().to_string()).unwrap_or_default(),
        "game_dir": game_dir.as_ref().map(|path| path.display().to_string()),
        "wallpaper_dir": wallpaper_dir.display().to_string(),
        "checkpoint_path": checkpoint_path(global).display().to_string(),
        "game_log": runtime::game_log_path().display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

pub(crate) fn execute_paths(
    global: &Global,
    open: bool,
    target: Option<&str>,
) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let settings_path = global.settings_path();
    let config_dir = settings_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let wallpaper_dir = wallpaper::pack_dir_for_settings(&settings_path);
    let client = spawn_backend().ok();
    let game_dir = resolve_optional_game_dir(&settings, global, client.as_ref());
    let mut data = json!({
        "config": config_dir.display().to_string(),
        "settings": settings_path.display().to_string(),
        "wallpaper": wallpaper_dir.display().to_string(),
        "backend": managed::backend_dir().display().to_string(),
        "game": game_dir.as_ref().map(|path| path.display().to_string()),
        "log": runtime::game_log_path().display().to_string(),
        "checkpoint": checkpoint_path(global).display().to_string(),
    });
    if open {
        let target_key = target.unwrap_or("config");
        let Some(value) = data.get(target_key) else {
            return Err(CliError::usage(format!(
                "未知路径目标：{target_key}（可选 config / settings / wallpaper / backend / game / log / checkpoint）"
            )));
        };
        let Some(path) = value.as_str() else {
            return Err(CliError::runtime(format!(
                "路径 {target_key} 尚未设置，无法打开"
            )));
        };
        if target_key == "config" {
            fs::create_dir_all(path)
                .map_err(|error| CliError::runtime(format!("无法创建配置目录 {path}：{error}")))?;
        }
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            return Err(CliError::runtime(format!("无法打开 {path}：{error}")));
        }
        data["opened"] = json!(path);
    }
    Ok(data)
}

pub(crate) fn execute_self_update() -> Result<Value, CliError> {
    let latest = release::fetch_latest_release_tag().map_err(CliError::runtime)?;
    let current = env!("CARGO_PKG_VERSION");
    Ok(json!({
        "current": current,
        "latest": latest,
        "update_available": release::is_newer_version(&latest, current),
        "release_url": release::RELEASES_URL,
    }))
}
