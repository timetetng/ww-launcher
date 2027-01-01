use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wallpaper::WallpaperPackStatus;

pub use crate::paths::settings_path;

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
    pub update_channel: String,
    pub update_github_mirror: String,
    pub update_pypi_mirror: String,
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
            update_channel: "auto".into(),
            update_github_mirror: String::new(),
            update_pypi_mirror: String::new(),
        }
    }
}

impl AppSettings {
    #[cfg(test)]
    pub fn normalize(&mut self) {
        let pack = self
            .wallpaper
            .is_some()
            .then(|| crate::wallpaper::status_at(&crate::wallpaper::pack_dir()));
        self.normalize_with_optional_pack(pack.as_ref());
    }

    pub fn normalize_with_pack_dir(&mut self, pack_dir: &Path) {
        let pack = self
            .wallpaper
            .is_some()
            .then(|| crate::wallpaper::status_at(pack_dir));
        self.normalize_with_optional_pack(pack.as_ref());
    }

    #[cfg(test)]
    pub fn normalize_with_pack(&mut self, pack: &WallpaperPackStatus) {
        self.normalize_with_optional_pack(Some(pack));
    }

    fn normalize_with_optional_pack(&mut self, pack: Option<&WallpaperPackStatus>) {
        self.rotate_secs = self.rotate_secs.clamp(5, 300);
        if !matches!(self.start_page.as_str(), "home" | "install") {
            self.start_page = "home".into();
        }
        if !matches!(self.progress_style.as_str(), "material" | "water") {
            self.progress_style = "water".into();
        }
        if !matches!(self.theme_mode.as_str(), "wallpaper" | "custom") {
            self.theme_mode = "wallpaper".into();
        }
        if !matches!(self.update_channel.as_str(), "auto" | "official" | "mirror") {
            self.update_channel = "auto".into();
        }
        self.update_github_mirror =
            normalize_mirror_url_input(&self.update_github_mirror).unwrap_or_default();
        self.update_pypi_mirror =
            normalize_mirror_url_input(&self.update_pypi_mirror).unwrap_or_default();
        if self.ui_font.trim().is_empty() {
            self.ui_font = "Noto Sans CJK SC".into();
        }
        if self.data_font.trim().is_empty() {
            self.data_font = "JetBrainsMono NF".into();
        }
        self.glass_opacity = self.glass_opacity.clamp(30, 100);
        self.background_brightness = self.background_brightness.clamp(20, 100);
        self.background_blur = self.background_blur.min(32);
        if !matches!(
            self.tab_animation_curve.as_str(),
            "jelly" | "custom" | "bezier-out" | "bezier-in-out" | "bezier-in" | "linear"
        ) {
            self.tab_animation_curve = "custom".into();
        }
        let bezier = self.tab_animation_bezier;
        if bezier.iter().any(|value| !value.is_finite()) {
            self.tab_animation_bezier = [0.34, 1.56, 0.64, 1.0];
        } else {
            self.tab_animation_bezier = [
                bezier[0].clamp(0.0, 1.0),
                bezier[1].clamp(-1.0, 2.0),
                bezier[2].clamp(0.0, 1.0),
                bezier[3].clamp(-1.0, 2.0),
            ];
        }
        self.tab_animation_speed = self.tab_animation_speed.clamp(50, 200);
        if crate::theme::parse_hex_color(&self.theme_color).is_none() {
            self.theme_color = "#7FE0E6".into();
        }
        if !matches!(self.wallpaper_source.as_str(), "official" | "custom") {
            self.wallpaper_source = "official".into();
        }
        let custom_valid = matches!(
            self.custom_wallpaper_kind.as_deref(),
            Some("file" | "directory")
        ) && self
            .custom_wallpaper_path
            .as_deref()
            .is_some_and(|path| !path.trim().is_empty());
        if !custom_valid {
            self.custom_wallpaper_kind = None;
            self.custom_wallpaper_path = None;
            if self.wallpaper_source == "custom" {
                self.wallpaper_source = "official".into();
            }
        }
        if let Some(key) = self.wallpaper.clone() {
            let fallback;
            let pack = match pack {
                Some(pack) => pack,
                None => {
                    fallback = crate::wallpaper::status_at(&crate::wallpaper::pack_dir());
                    &fallback
                }
            };
            let available = crate::wallpaper_keys::source_wallpaper_keys(
                &self.wallpaper_source,
                self.custom_wallpaper_kind.as_deref(),
                self.custom_wallpaper_path.as_deref(),
                pack,
            );
            if !available.iter().any(|candidate| candidate == &key) {
                self.wallpaper = None;
            }
        }
    }

    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    pub fn load_from(path: &Path) -> Self {
        let pack_dir = crate::wallpaper::pack_dir_for_settings(path);
        Self::load_from_with_pack_dir(path, &pack_dir)
    }

    pub fn load_from_with_pack_dir(path: &Path, pack_dir: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        let mut settings: Self = serde_json::from_str(&text).unwrap_or_default();
        settings.normalize_with_pack_dir(pack_dir);
        settings
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&settings_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("无法创建配置目录 {}：{error}", parent.display()))?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| format!("无法序列化应用设置：{error}"))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|error| format!("无法写入 {}：{error}", tmp.display()))?;
        fs::rename(&tmp, path).map_err(|error| format!("无法保存 {}：{error}", path.display()))?;
        Ok(())
    }
}

pub fn normalize_mirror_url_input(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .ok_or_else(|| "镜像地址必须以 http:// 或 https:// 开头".to_string())?;
    if rest.is_empty() || rest.starts_with('/') {
        return Err("镜像地址缺少主机名".to_string());
    }
    Ok(if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    })
}

pub fn config_values(settings: &AppSettings) -> Result<serde_json::Map<String, Value>, String> {
    let value =
        serde_json::to_value(settings).map_err(|error| format!("无法序列化应用设置：{error}"))?;
    value
        .as_object()
        .cloned()
        .ok_or_else(|| "应用设置不是 JSON 对象".to_string())
}

fn config_known_key(key: &str) -> Result<(), String> {
    let defaults = serde_json::to_value(AppSettings::default())
        .map_err(|error| format!("无法序列化默认设置：{error}"))?;
    if defaults
        .as_object()
        .is_some_and(|map| map.contains_key(key))
    {
        Ok(())
    } else {
        Err(format!("未知配置项：{key}"))
    }
}

pub fn config_get_value(settings: &AppSettings, key: &str) -> Result<Value, String> {
    config_known_key(key)?;
    config_values(settings)?
        .get(key)
        .cloned()
        .ok_or_else(|| format!("未知配置项：{key}"))
}

fn parse_config_value(current: &Value, raw: &str) -> Result<Value, String> {
    match current {
        Value::Bool(_) => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(Value::Bool(true)),
            "false" | "0" | "no" | "off" => Ok(Value::Bool(false)),
            other => Err(format!("应为布尔值（true/false）：{other}")),
        },
        Value::Number(number) => {
            let trimmed = raw.trim();
            if number.is_u64() {
                let parsed: u64 = trimmed
                    .parse()
                    .map_err(|_| format!("应为非负整数：{trimmed}"))?;
                Ok(Value::Number(parsed.into()))
            } else {
                let parsed: f64 = trimmed
                    .parse()
                    .map_err(|_| format!("应为数字：{trimmed}"))?;
                serde_json::Number::from_f64(parsed)
                    .map(Value::Number)
                    .ok_or_else(|| format!("数字无效：{trimmed}"))
            }
        }
        Value::String(_) => Ok(Value::String(raw.to_string())),
        Value::Null => {
            if raw.trim().eq_ignore_ascii_case("null") {
                Ok(Value::Null)
            } else {
                Ok(Value::String(raw.to_string()))
            }
        }
        Value::Array(_) => {
            let trimmed = raw.trim();
            if trimmed.starts_with('[') {
                serde_json::from_str(trimmed).map_err(|error| format!("应为 JSON 数组：{error}"))
            } else {
                let items = trimmed
                    .split(',')
                    .map(|part| {
                        let part = part.trim();
                        if let Ok(integer) = part.parse::<i64>() {
                            return Ok(Value::from(integer));
                        }
                        if let Ok(float) = part.parse::<f64>() {
                            return serde_json::Number::from_f64(float)
                                .map(Value::Number)
                                .ok_or_else(|| "数字无效".to_string());
                        }
                        Err(format!("应为数字列表：{part}"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Value::Array(items))
            }
        }
        Value::Object(_) => {
            serde_json::from_str(raw.trim()).map_err(|error| format!("应为 JSON 对象：{error}"))
        }
    }
}

fn prepare_config_value(key: &str, current: &Value, raw: &str) -> Result<Value, String> {
    let value = parse_config_value(current, raw)
        .map_err(|error| format!("配置值无效（{key}）：{error}"))?;
    prepare_typed_config_value(key, value)
}

fn prepare_typed_config_value(key: &str, value: Value) -> Result<Value, String> {
    if matches!(key, "update_github_mirror" | "update_pypi_mirror") {
        let raw = value
            .as_str()
            .ok_or_else(|| format!("配置值无效（{key}）：应为字符串"))?;
        return Ok(Value::String(
            normalize_mirror_url_input(raw)
                .map_err(|error| format!("配置值无效（{key}）：{error}"))?,
        ));
    }
    if key == "env_vars" {
        let raw = value
            .as_str()
            .ok_or_else(|| format!("配置值无效（{key}）：应为字符串"))?;
        crate::config_parse::parse_env_vars(raw)
            .map_err(|error| format!("配置值无效（{key}）：{error}"))?;
    }
    if key == "resolution" {
        let raw = value
            .as_str()
            .ok_or_else(|| format!("配置值无效（{key}）：应为字符串"))?;
        crate::config_parse::parse_resolution(raw)
            .map_err(|error| format!("配置值无效（{key}）：{error}"))?;
    }
    Ok(value)
}

fn apply_config_updates(
    settings: &mut AppSettings,
    mut next_map: serde_json::Map<String, Value>,
    requested: serde_json::Map<String, Value>,
    pack_dir: &Path,
) -> Result<serde_json::Map<String, Value>, String> {
    for (key, value) in &requested {
        next_map.insert(key.clone(), value.clone());
    }
    let mut next: AppSettings = serde_json::from_value(Value::Object(next_map))
        .map_err(|error| format!("配置值无效：{error}"))?;
    next.normalize_with_pack_dir(pack_dir);
    let actual_map = config_values(&next)?;
    for (key, requested_value) in &requested {
        let actual = actual_map
            .get(key)
            .cloned()
            .ok_or_else(|| format!("未知配置项：{key}"))?;
        let allow_adjustment = matches!(requested_value, Value::Number(_) | Value::Array(_));
        if !allow_adjustment && &actual != requested_value {
            let hint = if key.starts_with("wallpaper") || key.starts_with("custom_wallpaper") {
                "；相互依赖的壁纸配置请使用 wallpaper set 或 wallpaper source"
            } else {
                ""
            };
            return Err(format!(
                "配置项无效（{key}）：请求 {}，校验后为 {}{hint}",
                display_value(requested_value),
                display_value(&actual)
            ));
        }
    }
    *settings = next;
    Ok(actual_map)
}

#[cfg(test)]
pub fn config_set_value(settings: &mut AppSettings, key: &str, raw: &str) -> Result<Value, String> {
    config_set_value_with_pack_dir(settings, key, raw, &crate::wallpaper::pack_dir())
}

pub fn config_set_value_with_pack_dir(
    settings: &mut AppSettings,
    key: &str,
    raw: &str,
    pack_dir: &Path,
) -> Result<Value, String> {
    let updates = [(key.to_string(), raw.to_string())];
    let mut updated = config_set_values_with_pack_dir(settings, &updates, pack_dir)?;
    updated
        .remove(key)
        .ok_or_else(|| format!("未知配置项：{key}"))
}

#[cfg(test)]
pub fn config_set_values(
    settings: &mut AppSettings,
    updates: &[(String, String)],
) -> Result<serde_json::Map<String, Value>, String> {
    config_set_values_with_pack_dir(settings, updates, &crate::wallpaper::pack_dir())
}

pub fn config_set_values_with_pack_dir(
    settings: &mut AppSettings,
    updates: &[(String, String)],
    pack_dir: &Path,
) -> Result<serde_json::Map<String, Value>, String> {
    let map = config_values(settings)?;
    let mut requested = serde_json::Map::new();
    for (key, raw) in updates {
        let current = map.get(key).ok_or_else(|| format!("未知配置项：{key}"))?;
        let value = prepare_config_value(key, current, raw)?;
        requested.insert(key.clone(), value);
    }
    apply_config_updates(settings, map, requested, pack_dir)
}

#[cfg(test)]
pub fn config_set_json_values(
    settings: &mut AppSettings,
    updates: serde_json::Map<String, Value>,
) -> Result<serde_json::Map<String, Value>, String> {
    config_set_json_values_with_pack_dir(settings, updates, &crate::wallpaper::pack_dir())
}

pub fn config_set_json_values_with_pack_dir(
    settings: &mut AppSettings,
    updates: serde_json::Map<String, Value>,
    pack_dir: &Path,
) -> Result<serde_json::Map<String, Value>, String> {
    let map = config_values(settings)?;
    let mut requested = serde_json::Map::new();
    for (key, value) in updates {
        if !map.contains_key(&key) {
            return Err(format!("未知配置项：{key}"));
        }
        let value = prepare_typed_config_value(&key, value)?;
        requested.insert(key, value);
    }
    apply_config_updates(settings, map, requested, pack_dir)
}

pub fn config_unset_at(path: &Path, key: &str) -> Result<(), String> {
    config_known_key(key)?;
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(format!("无法读取 {}：{error}", path.display())),
    };
    let mut value: Value =
        serde_json::from_str(&text).map_err(|error| format!("配置文件不是有效 JSON：{error}"))?;
    let Some(map) = value.as_object_mut() else {
        return Err("配置文件根节点不是 JSON 对象".into());
    };
    map.remove(key);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建配置目录 {}：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(&value)
        .map_err(|error| format!("无法序列化配置文件：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text).map_err(|error| format!("无法写入 {}：{error}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|error| format!("无法保存 {}：{error}", path.display()))?;
    Ok(())
}

pub fn load_system_fonts() -> Vec<String> {
    let mut families = BTreeSet::new();
    families.insert("Noto Sans CJK SC".to_string());
    families.insert("JetBrainsMono NF".to_string());
    if let Ok(output) = std::process::Command::new("fc-list")
        .args([":", "family"])
        .output()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some(first) = line.split(',').next() {
                let name = first.trim();
                if !name.is_empty() {
                    families.insert(name.to_string());
                }
            }
        }
    }
    families.into_iter().collect()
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
