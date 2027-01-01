use std::path::PathBuf;

use serde_json::Value;
use ww_launcher::backend::BackendError;

use super::settings::AppSettings;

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
            .unwrap_or_default();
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
        })
    }
}

pub const APPLY_POLICY_IMMEDIATE: &str = "immediate";
pub const APPLY_POLICY_WAIT: &str = "wait_until_maintenance";

#[derive(Clone, Debug, Default)]
pub struct UpdateCheck {
    pub tool_version: Option<String>,
    pub latest_tool_version: Option<String>,
    pub tool_update_available: bool,
    pub game_update_available: bool,
    pub game_latest_version: Option<String>,
    pub game_update_predownload: bool,
    pub game_update_cached: bool,
    pub game_update_release_kind: String,
    pub game_update_apply_policy: String,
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
            game_update_release_kind: text("game_update_release_kind").unwrap_or_default(),
            game_update_apply_policy: text("game_update_apply_policy").unwrap_or_default(),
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
                "incremental_error" => "更新失败",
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
