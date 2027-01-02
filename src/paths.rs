//! 启动器配置、数据与缓存目录。

use std::env;
use std::path::PathBuf;

fn env_dir(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

#[cfg(target_os = "windows")]
pub fn home_dir() -> Option<PathBuf> {
    dirs::home_dir().or_else(|| env_dir("HOME"))
}

#[cfg(not(target_os = "windows"))]
pub fn home_dir() -> Option<PathBuf> {
    env_dir("HOME").or_else(dirs::home_dir)
}

fn home_or_dot() -> PathBuf {
    home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_base() -> PathBuf {
    env_dir("XDG_CONFIG_HOME")
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| home_or_dot().join(".config"))
}

#[cfg(target_os = "windows")]
fn platform_data_base() -> Option<PathBuf> {
    dirs::data_local_dir().or_else(dirs::data_dir)
}

#[cfg(not(target_os = "windows"))]
fn platform_data_base() -> Option<PathBuf> {
    None
}

pub fn data_base() -> PathBuf {
    env_dir("XDG_DATA_HOME")
        .or_else(platform_data_base)
        .unwrap_or_else(|| home_or_dot().join(".local").join("share"))
}

#[cfg(target_os = "windows")]
fn platform_cache_base() -> Option<PathBuf> {
    dirs::cache_dir()
}

#[cfg(not(target_os = "windows"))]
fn platform_cache_base() -> Option<PathBuf> {
    None
}

pub fn cache_base() -> PathBuf {
    env_dir("XDG_CACHE_HOME")
        .or_else(platform_cache_base)
        .unwrap_or_else(|| home_or_dot().join(".cache"))
}

pub fn config_dir() -> PathBuf {
    config_base().join("ww-launcher")
}

pub fn data_dir() -> PathBuf {
    data_base().join("ww-launcher")
}

pub fn cache_dir() -> PathBuf {
    cache_base().join("ww-launcher")
}

pub fn settings_path() -> PathBuf {
    if let Some(path) = env_dir("WW_LAUNCHER_CONFIG") {
        return path;
    }
    config_dir().join("settings.json")
}
