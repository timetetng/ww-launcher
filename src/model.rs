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

pub fn server_spec(key: &str) -> Option<ServerSpec> {
    SERVERS.iter().find(|server| server.key == key).copied()
}

pub fn server_name(key: &str) -> &'static str {
    server_spec(key)
        .map(|server| server.name)
        .unwrap_or("未知服务器")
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
    pub auto_rotate: bool,
    pub rotate_secs: u64,
    pub reduce_motion: bool,
    pub wave_motion: bool,
    pub start_page: String,
    pub wallpaper: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            game_dir: String::new(),
            auto_rotate: true,
            rotate_secs: 15,
            reduce_motion: false,
            wave_motion: true,
            start_page: "home".into(),
            wallpaper: None,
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
    pub schedule_target: Option<String>,
    pub schedule_predownload: Option<String>,
    pub schedule_maintenance: Option<String>,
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
            .unwrap_or_default();
        let schedule = object.get("schedule").and_then(Value::as_object);
        let schedule_text = |key: &str| {
            schedule
                .and_then(|map| map.get(key))
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        Ok(Self {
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
            schedule_target: schedule_text("target"),
            schedule_predownload: schedule_text("predownload"),
            schedule_maintenance: schedule_text("maintenance"),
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

#[derive(Clone, Debug, Default)]
pub struct SetupStatus {
    pub script: Option<String>,
    pub script_exists: bool,
    pub run_ww: Option<String>,
    pub run_ww_exists: bool,
    pub game_dir: Option<String>,
    pub game_exists: bool,
}

impl SetupStatus {
    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Some(object) = value.as_object() else {
            return Err("运行环境检查响应不是 JSON 对象".into());
        };
        let text = |key: &str| {
            object
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(ToString::to_string)
        };
        Ok(Self {
            script: text("script"),
            script_exists: object
                .get("script_exists")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            run_ww: text("run_ww"),
            run_ww_exists: object
                .get("run_ww_exists")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            game_dir: text("game_dir"),
            game_exists: object
                .get("game_exists")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        })
    }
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

pub fn error_code(error: &BackendError) -> Option<&str> {
    match error {
        BackendError::Server { code, .. } => Some(code.as_str()),
        _ => None,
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

        let setup = SetupStatus::from_value(&json!({
            "script": "/repo/scripts/setup-linux.sh",
            "script_exists": true,
            "run_ww": "/home/u/.local/bin/run_ww",
            "run_ww_exists": true
        }))
        .unwrap();
        assert!(setup.script_exists && setup.run_ww_exists);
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
