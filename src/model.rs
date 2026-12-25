use std::env;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ww_launcher::backend::BackendError;

pub const SERVERS: [ServerSpec; 3] = [
    ServerSpec {
        key: "cn",
        name: "官服",
        color: 0x8ED2FFFF,
    },
    ServerSpec {
        key: "bilibili",
        name: "B 服",
        color: 0xFFA6BAFF,
    },
    ServerSpec {
        key: "global",
        name: "国际服",
        color: 0x75E4DCFF,
    },
];

#[derive(Clone, Copy)]
pub struct ServerSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub color: u32,
}

pub fn tier_index(tier: &str) -> Option<usize> {
    match tier.to_ascii_uppercase().as_str() {
        "SD" => Some(0),
        "HD" => Some(1),
        "UHD" => Some(2),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub game_dir: String,
    pub launch_command: String,
    pub proton_version: String,
    pub proton_dir: String,
    pub prefix_path: String,
    pub env_vars: String,
    pub fps_overlay: bool,
    pub gamemode: bool,
    pub gamescope: bool,
    pub resolution: String,
    pub fullscreen: bool,
    pub extra_args: String,
    pub auto_rotate: bool,
    pub rotate_secs: u64,
    pub reduce_motion: bool,
    pub wave_motion: bool,
    pub progress_style: String,
    pub start_page: String,
    pub theme_mode: String,
    pub theme_color: String,
    pub ui_font: String,
    pub data_font: String,
    pub background_blur: u8,
    pub background_brightness: u8,
    pub glass_opacity: u8,
    pub tab_animation: bool,
    pub tab_animation_curve: String,
    pub tab_animation_bezier: [f32; 4],
    pub tab_animation_speed: u8,
    pub wallpaper: Option<String>,
    pub wallpaper_source: String,
    pub custom_wallpaper_kind: Option<String>,
    pub custom_wallpaper_path: Option<String>,
    pub skip_server_switch_confirm: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            launch_command: String::new(),
            proton_version: "latest".into(),
            proton_dir: String::new(),
            prefix_path: String::new(),
            env_vars: String::new(),
            fps_overlay: false,
            gamemode: true,
            gamescope: false,
            resolution: String::new(),
            fullscreen: false,
            extra_args: String::new(),
            auto_rotate: true,
            rotate_secs: 15,
            reduce_motion: false,
            wave_motion: true,
            progress_style: "water".into(),
            start_page: "home".into(),
            theme_mode: "wallpaper".into(),
            theme_color: "#7FE0E6".into(),
            ui_font: "Noto Sans CJK SC".into(),
            data_font: "JetBrainsMono NF".into(),
            background_blur: 0,
            background_brightness: 80,
            glass_opacity: 70,
            tab_animation: true,
            tab_animation_curve: "custom".into(),
            tab_animation_bezier: [0.34, 1.56, 0.64, 1.0],
            tab_animation_speed: 100,
            wallpaper: None,
            wallpaper_source: "official".into(),
            custom_wallpaper_kind: None,
            custom_wallpaper_path: None,
            skip_server_switch_confirm: false,
        }
    }
}

impl AppSettings {
    pub fn load() -> Self {
        let path = settings_path();
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut settings: Self = serde_json::from_str(&text).unwrap_or_default();
        settings.rotate_secs = settings.rotate_secs.clamp(5, 300);
        if !matches!(settings.start_page.as_str(), "home" | "install") {
            settings.start_page = "home".into();
        }
        if !matches!(settings.progress_style.as_str(), "material" | "water") {
            settings.progress_style = "water".into();
        }
        if !matches!(settings.theme_mode.as_str(), "wallpaper" | "custom") {
            settings.theme_mode = "wallpaper".into();
        }
        if settings.ui_font.trim().is_empty() {
            settings.ui_font = "Noto Sans CJK SC".into();
        }
        if settings.data_font.trim().is_empty() {
            settings.data_font = "JetBrainsMono NF".into();
        }
        settings.glass_opacity = settings.glass_opacity.clamp(30, 100);
        settings.background_brightness = settings.background_brightness.clamp(20, 100);
        settings.background_blur = settings.background_blur.min(32);
        if !matches!(
            settings.tab_animation_curve.as_str(),
            "jelly" | "custom" | "bezier-out" | "bezier-in-out" | "bezier-in" | "linear"
        ) {
            settings.tab_animation_curve = "custom".into();
        }
        let bezier = settings.tab_animation_bezier;
        if bezier.iter().any(|value| !value.is_finite()) {
            settings.tab_animation_bezier = [0.34, 1.56, 0.64, 1.0];
        } else {
            settings.tab_animation_bezier = [
                bezier[0].clamp(0.0, 1.0),
                bezier[1].clamp(-1.0, 2.0),
                bezier[2].clamp(0.0, 1.0),
                bezier[3].clamp(-1.0, 2.0),
            ];
        }
        settings.tab_animation_speed = settings.tab_animation_speed.clamp(50, 200);
        if crate::theme::parse_hex_color(&settings.theme_color).is_none() {
            settings.theme_color = "#7FE0E6".into();
        }
        if !matches!(settings.wallpaper_source.as_str(), "official" | "custom") {
            settings.wallpaper_source = "official".into();
        }
        let custom_valid = matches!(
            settings.custom_wallpaper_kind.as_deref(),
            Some("file" | "directory")
        ) && settings
            .custom_wallpaper_path
            .as_deref()
            .is_some_and(|path| !path.trim().is_empty());
        if !custom_valid {
            settings.custom_wallpaper_kind = None;
            settings.custom_wallpaper_path = None;
            if settings.wallpaper_source == "custom" {
                settings.wallpaper_source = "official".into();
            }
        }
        settings
    }

    pub fn save(&self) -> Result<(), String> {
        let path = settings_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("无法创建配置目录 {}：{error}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("无法序列化应用设置：{error}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|error| format!("无法写入 {}：{error}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|error| format!("无法保存 {}：{error}", path.display()))?;
        Ok(())
    }
}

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

#[derive(Clone, Debug, Default)]
pub struct RealStatus {
    pub game_dir: Option<String>,
    pub server: Option<String>,
    pub game_version: Option<String>,
    pub active_tier: Option<String>,
    pub tool_version: Option<String>,
    pub latest_tool_version: Option<String>,
    pub update_available: bool,
    pub disk_free_bytes: Option<u64>,
    pub cache_bytes: Option<u64>,
    pub incomplete: Vec<String>,
}

impl RealStatus {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("响应不是 JSON 对象".into());
        };
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        let incomplete = object
            .get("incomplete")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(ToString::to_string)
                    .collect()
            })
            .unwrap_or_default();        Ok(Self {
            game_dir: text("game_dir"),
            server: text("server"),
            game_version: text("game_version"),
            active_tier: text("active_tier"),
            tool_version: text("tool_version"),
            latest_tool_version: text("latest_tool_version"),
            update_available: object
                .get("update_available")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            disk_free_bytes: object.get("disk_free_bytes").and_then(Value::as_u64),
            cache_bytes: object.get("cache_bytes").and_then(Value::as_u64),
            incomplete,
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct UpdateCheck {
    pub tool_version: Option<String>,
    pub latest_tool_version: Option<String>,
    pub tool_update_available: bool,
    pub game_update_available: bool,
    pub game_latest_version: Option<String>,
    pub game_update_predownload: bool,
    pub game_update_cached: bool,
    pub maintenance_end: Option<f64>,
}

impl UpdateCheck {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let object = value
            .as_object()
            .ok_or_else(|| "更新检查响应不是 JSON 对象".to_string())?;
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        let number = |key: &str| object.get(key).and_then(Value::as_f64);
        Ok(Self {
            tool_version: text("tool_version"),
            latest_tool_version: text("latest_tool_version"),
            tool_update_available: object
                .get("update_available")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            game_update_available: object
                .get("game_update_available")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            game_latest_version: text("game_latest_version"),
            game_update_predownload: object
                .get("game_update_predownload")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            game_update_cached: object
                .get("game_update_cached")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            maintenance_end: number("maintenance_end"),
        })
    }
}

#[derive(Clone, Debug)]
pub struct ConfigItem {
    pub key: String,
    pub value: Value,
    pub source: String,
    pub description: String,
}

#[derive(Clone, Debug)]
pub struct ConfigSnapshot {
    pub config_file: Option<String>,
    pub items: Vec<ConfigItem>,
}

impl ConfigSnapshot {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("配置响应不是 JSON 对象".into());
        };
        let config_file = object
            .get("config_file")
            .and_then(Value::as_str)
            .map(ToString::to_string);
        let items = object
            .get("items")
            .and_then(Value::as_array)
            .ok_or_else(|| "配置响应缺少 items".to_string())?
            .iter()
            .filter_map(|item| {
                let item = item.as_object()?;
                Some(ConfigItem {
                    key: item.get("key")?.as_str()?.to_string(),
                    value: item.get("value").cloned().unwrap_or(Value::Null),
                    source: item
                        .get("source")
                        .and_then(Value::as_str)
                        .unwrap_or("default")
                        .to_string(),
                    description: item
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                })
            })
            .collect();
        Ok(Self { config_file, items })
    }

    pub fn value(&self, key: &str) -> Option<&Value> {
        self.items
            .iter()
            .find(|item| item.key == key)
            .map(|item| &item.value)
    }
}

#[derive(Clone, Debug)]
pub struct ResourceTier {
    pub tier: String,
    pub state: String,
    pub present: bool,
    pub active: bool,
}

impl ResourceTier {
    pub fn from_values(value: &Value) -> Result<Vec<Self>, String> {
        let list = value
            .get("tiers")
            .and_then(Value::as_array)
            .ok_or_else(|| "资源响应缺少 tiers".to_string())?;
        Ok(list
            .iter()
            .filter_map(|item| {
                let item = item.as_object()?;
                Some(Self {
                    tier: item.get("tier")?.as_str()?.to_uppercase(),
                    state: item
                        .get("state")
                        .and_then(Value::as_str)
                        .unwrap_or("missing")
                        .to_string(),
                    present: item
                        .get("present")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    active: item.get("active").and_then(Value::as_bool).unwrap_or(false),
                })
            })
            .collect())
    }

    pub fn installed(&self) -> bool {
        self.state == "installed"
    }

    pub fn state_label(&self) -> &'static str {
        match self.state.as_str() {
            "installed" => "已安装",
            "unfinished" => "未完成",
            "unverified" => "待校验",
            _ => "未安装",
        }
    }
}

#[derive(Clone, Debug)]
pub struct CleanUsage {
    pub logical: u64,
    pub exclusive: u64,
}

#[derive(Clone, Debug)]
pub struct CleanTarget {
    pub key: String,
    pub label: String,
    pub cleanup: String,
    pub server: Option<String>,
    pub active: bool,
    pub empty: bool,
    pub detail: String,
    pub usage: CleanUsage,
    pub blocked: Option<String>,
}

#[derive(Clone, Debug)]
pub struct CleanCategory {
    pub label: String,
    pub description: String,
    pub targets: Vec<CleanTarget>,
}

pub fn parse_clean_categories(value: &Value) -> Result<Vec<CleanCategory>, String> {
    let list = value
        .get("categories")
        .and_then(Value::as_array)
        .ok_or_else(|| "清理响应缺少 categories".to_string())?;
    Ok(list
        .iter()
        .filter_map(|item| {
            let item = item.as_object()?;
            let targets = item
                .get("targets")
                .and_then(Value::as_array)
                .map(|rows| {
                    rows.iter()
                        .filter_map(|row| {
                            let row = row.as_object()?;
                            let usage = row.get("usage").and_then(Value::as_object);
                            Some(CleanTarget {
                                key: row.get("key")?.as_str()?.to_string(),
                                label: row
                                    .get("label")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                cleanup: row
                                    .get("cleanup")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                server: row
                                    .get("server")
                                    .and_then(Value::as_str)
                                    .map(ToString::to_string),
                                active: row.get("active").and_then(Value::as_bool).unwrap_or(false),
                                empty: row.get("empty").and_then(Value::as_bool).unwrap_or(false),
                                detail: row
                                    .get("detail")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string(),
                                usage: CleanUsage {
                                    logical: usage
                                        .and_then(|map| map.get("logical"))
                                        .and_then(Value::as_u64)
                                        .unwrap_or(0),
                                    exclusive: usage
                                        .and_then(|map| map.get("exclusive"))
                                        .and_then(Value::as_u64)
                                        .unwrap_or(0),
                                },
                                blocked: row
                                    .get("blocked")
                                    .and_then(Value::as_str)
                                    .map(ToString::to_string),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(CleanCategory {
                label: item
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                description: item
                    .get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                targets,
            })
        })
        .collect())
}

#[derive(Clone, Debug)]
pub struct LogLookup {
    pub found: bool,
    pub url: Option<String>,
    pub reason: Option<String>,
}

impl LogLookup {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("日志响应不是 JSON 对象".into());
        };
        Ok(Self {
            found: object
                .get("found")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            url: object
                .get("url")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string),
            reason: object
                .get("reason")
                .and_then(Value::as_str)
                .map(ToString::to_string),
        })
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub fn friendly_error(error: &BackendError) -> String {
    match error {
        BackendError::Spawn(message) => {
            format!("无法启动 ww-manager：{message}")
        }
        BackendError::Io(message) => format!("与 ww-manager 通信失败：{message}"),
        BackendError::Protocol(message) => format!("协议错误：{message}"),
        BackendError::Disconnected { message } => format!("与 ww-manager 的连接已断开：{message}"),
        BackendError::Server { code, message } => {
            let title = match code.as_str() {
                "game_path_missing" => "尚未设置游戏目录",
                "path_not_found" => "游戏目录不存在",
                "runtime_not_found" => "未安装 run_ww",
                "runtime_check_failed" => "运行环境检查失败",
                "launch_failed" => "无法启动游戏",
                "setup_script_missing" => "未找到安装脚本",
                "setup_failed" => "安装脚本执行失败",
                "method_not_found" => "当前 ww-manager 不支持该操作",
                "tier_not_installed" => "该画质档位尚未完整安装",
                "confirmation_required" => "需要确认后才能执行",
                "target_blocked" => "该清理项当前不可清理",
                "disk_space" => "磁盘空间不足",
                "network_error" => "网络请求失败",
                "config_error" => "配置无效",
                "invalid_params" => "请求参数无效",
                "not_found" => "未找到目标",
                "cancelled" => "操作已取消",
                "incremental_error" => "增量更新失败",
                "verify_failed" => "文件校验发现问题",
                "internal_error" => "ww-manager 内部错误",
                _ => "ww-manager 返回错误",
            };
            if message.is_empty() || message == code {
                title.to_string()
            } else {
                format!("{title}：{message}")
            }
        }
    }
}


pub fn game_path_from(settings: &AppSettings, config: Option<&ConfigSnapshot>) -> Option<PathBuf> {
    let raw = if !settings.game_dir.trim().is_empty() {
        settings.game_dir.trim()
    } else {
        config
            .and_then(|snapshot| snapshot.value("default_path"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("")
    };
    if raw.is_empty() {
        None
    } else {
        Some(PathBuf::from(raw))
    }
}

pub fn edit_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn display_value(value: &Value) -> String {
    match value {
        Value::String(text) => {
            if text.is_empty() {
                "（空）".into()
            } else {
                text.clone()
            }
        }
        Value::Bool(flag) => {
            if *flag {
                "开启".into()
            } else {
                "关闭".into()
            }
        }
        Value::Null => "未设置".into(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn parses_status_and_formats_bytes() {
        let status = RealStatus::from_value(&json!({
            "game_dir": "/games/ww",
            "server": "bilibili",
            "game_version": "4.0.0",
            "active_tier": "hd",
            "incomplete": ["uhd", "common"],
            "disk_free_bytes": 123456789
        }))
        .unwrap();
        assert_eq!(status.server.as_deref(), Some("bilibili"));
        assert_eq!(status.incomplete, vec!["uhd", "common"]);
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
    }

    #[test]
    fn parses_config_resources_and_setup() {
        let config = ConfigSnapshot::from_value(&json!({
            "config_file": "/tmp/config.json",
            "items": [{"key": "lang", "value": "zh", "source": "default", "description": "界面语言"}]
        }))
        .unwrap();
        assert_eq!(config.value("lang"), Some(&json!("zh")));

        let tiers = ResourceTier::from_values(&json!({
            "tiers": [
                {"tier": "hd", "version": "3.8.0", "state": "installed", "present": true, "active": true},
                {"tier": "sd", "state": "unfinished"}
            ]
        }))
        .unwrap();
        assert_eq!(tiers[0].tier, "HD");
        assert!(tiers[0].installed());
        assert_eq!(tiers[1].state_label(), "未完成");
    }

    #[test]
    fn parses_clean_categories() {
        let categories = parse_clean_categories(&json!({
            "categories": [{
                "key": "downloads",
                "label": "预下载和补丁缓存",
                "description": "缓存",
                "targets": [{
                    "key": "cache:packages",
                    "label": "分包缓存",
                    "cleanup": "uninstall",
                    "server": "cn",
                    "detail": "12 个文件",
                    "usage": {"files": 2, "logical": 100, "exclusive": 80, "shared": 20},
                    "blocked": null
                }]
            }]
        }))
        .unwrap();
        assert_eq!(categories[0].targets[0].usage.exclusive, 80);
        assert_eq!(categories[0].targets[0].server.as_deref(), Some("cn"));
    }
}
