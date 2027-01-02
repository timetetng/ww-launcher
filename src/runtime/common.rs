use super::*;

use crate::paths;

pub fn expand_home(value: &str) -> PathBuf {
    let value = value.trim();
    if value == "~"
        && let Some(home) = paths::home_dir()
    {
        return home;
    }
    if let Some(rest) = value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
        && let Some(home) = paths::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(value)
}

pub(crate) fn emit(log: &mut dyn FnMut(String), line: impl Into<String>) {
    log(line.into());
}

pub(crate) fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub(crate) fn normalize_cmdline(value: &str) -> String {
    value.replace('\\', "/").to_ascii_lowercase()
}

pub(crate) fn is_game_main_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("client-win64-shipping.exe")
        || lower_cmdline.contains("wutheringwaves.exe")
}

pub(crate) fn is_game_helper_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("krsdkexternal.exe")
        || lower_cmdline.contains("pcgameplatform.exe")
        || lower_cmdline.contains("game_security_protection.exe")
}

pub(crate) fn restart_lock_path(game_dir: &Path) -> PathBuf {
    game_dir.join("Client/Saved/KRLauncherGameRestarting.lock")
}

pub fn take_restart_lock(game_dir: &Path) -> bool {
    let path = restart_lock_path(game_dir);
    if path.is_file() {
        let _ = fs::remove_file(&path);
        true
    } else {
        false
    }
}

pub(crate) fn clear_restart_lock(game_dir: &Path) {
    let _ = fs::remove_file(restart_lock_path(game_dir));
}

pub(crate) fn read_game_version_from_state(game_dir: &Path) -> Option<String> {
    let candidates = [
        game_dir.join(".ww_manager/state.json"),
        game_dir.join("wwm_resource_state.json"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let version = value
            .get("game_version")
            .or_else(|| value.get("gameVersion"))
            .or_else(|| value.get("version"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        if let Some(version) = version {
            return Some(version.to_string());
        }
    }
    None
}

pub(crate) fn read_tier_from_state(game_dir: &Path) -> Option<String> {
    let candidates = [
        game_dir.join(".ww_manager/state.json"),
        game_dir.join("wwm_resource_state.json"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let tier = value
            .get("active_tier")
            .or_else(|| value.get("default_tier"))
            .or_else(|| value.get("tier"))
            .and_then(Value::as_str)
            .map(|tier| tier.to_ascii_lowercase());
        if let Some(tier) = tier
            && matches!(tier.as_str(), "sd" | "hd" | "uhd")
        {
            return Some(tier);
        }
    }
    None
}
