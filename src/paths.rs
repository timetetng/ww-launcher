//! 启动器配置文件路径。

use std::env;
use std::path::PathBuf;

pub fn settings_path() -> PathBuf {
    if let Some(path) = env::var_os("WW_LAUNCHER_CONFIG").filter(|value| !value.is_empty()) {
        return PathBuf::from(path);
    }
    let base = env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let home = env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            home.join(".config")
        });
    base.join("ww-launcher").join("settings.json")
}
