//! 首次启动向导使用的游戏目录发现逻辑。

use std::fs;
use std::path::{Path, PathBuf};

use crate::runtime;
use crate::wallpaper;

pub(crate) fn resolved_game_dir(path: &Path) -> Option<PathBuf> {
    if runtime::game_exe(path).is_file() {
        return Some(path.to_path_buf());
    }
    let nested = path.join("Wuthering Waves Game");
    if runtime::game_exe(&nested).is_file() {
        return Some(nested);
    }
    None
}

pub(crate) fn home_dir() -> Option<PathBuf> {
    crate::paths::home_dir()
}

pub(crate) fn ww_manager_config_path(home: &Path) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|value| !value.is_empty()) {
            return PathBuf::from(appdata)
                .join("ww_manager")
                .join("config.json");
        }
        return home
            .join("AppData")
            .join("Roaming")
            .join("ww_manager")
            .join("config.json");
    }
    #[cfg(not(target_os = "windows"))]
    {
        home.join(".config").join("ww_manager").join("config.json")
    }
}

pub(crate) fn parse_ww_manager_default_path(text: &str) -> Option<PathBuf> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let raw = value.get("default_path")?.as_str()?.trim();
    (!raw.is_empty()).then(|| wallpaper::resolve_user_path(raw))
}

pub(crate) fn ww_manager_recorded_game_dir() -> Option<PathBuf> {
    let home = home_dir()?;
    let text = fs::read_to_string(ww_manager_config_path(&home)).ok()?;
    parse_ww_manager_default_path(&text)
}

pub(crate) fn default_game_dir_path(home: &Path) -> PathBuf {
    home.join("Games").join("WutheringWaves")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ww_manager_default_path() {
        let path =
            parse_ww_manager_default_path(r#"{"default_path": "/home/user/Games/WutheringWaves"}"#);
        assert_eq!(path, Some(PathBuf::from("/home/user/Games/WutheringWaves")));
        assert_eq!(
            parse_ww_manager_default_path(r#"{"default_path": ""}"#),
            None
        );
        assert_eq!(parse_ww_manager_default_path("not json"), None);
    }

    #[test]
    fn default_game_dir_aligns_with_ww_manager_convention() {
        assert_eq!(
            default_game_dir_path(Path::new("/home/user")),
            PathBuf::from("/home/user/Games/WutheringWaves")
        );
    }
}
