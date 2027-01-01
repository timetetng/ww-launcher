use std::path::Path;

use serde_json::{Value, json};

use super::super::support::require_yes;
use super::super::types::{CliError, ConfigCmd};
use crate::model::{self, AppSettings};

#[cfg(test)]
pub(crate) fn run_config_at(command: ConfigCmd, path: &Path) -> Result<Value, CliError> {
    let pack_dir = crate::wallpaper::pack_dir_for_settings(path);
    run_config_at_with_pack_dir(command, path, &pack_dir)
}

pub(crate) fn run_config_at_with_pack_dir(
    command: ConfigCmd,
    path: &Path,
    pack_dir: &Path,
) -> Result<Value, CliError> {
    match command {
        ConfigCmd::List => {
            let settings = AppSettings::load_from_with_pack_dir(path, pack_dir);
            let values = model::config_values(&settings).map_err(CliError::runtime)?;
            Ok(json!({
                "path": path.display().to_string(),
                "values": values,
            }))
        }
        ConfigCmd::Get { key } => {
            let settings = AppSettings::load_from_with_pack_dir(path, pack_dir);
            let value = model::config_get_value(&settings, &key).map_err(CliError::runtime)?;
            Ok(json!({"key": key, "value": value}))
        }
        ConfigCmd::Set { pairs, json } => {
            let mut settings = AppSettings::load_from_with_pack_dir(path, pack_dir);
            if json.is_none() && pairs.len() == 1 {
                let (key, raw) = &pairs[0];
                let normalized =
                    model::config_set_value_with_pack_dir(&mut settings, key, raw, pack_dir)
                        .map_err(CliError::runtime)?;
                settings.save_to(path).map_err(CliError::runtime)?;
                return Ok(json!({
                    "key": key,
                    "value": normalized,
                    "path": path.display().to_string(),
                }));
            }
            let updated = if let Some(raw_json) = json {
                let value: Value = serde_json::from_str(&raw_json)
                    .map_err(|error| CliError::runtime(format!("--json 不是有效 JSON：{error}")))?;
                let object = value
                    .as_object()
                    .cloned()
                    .ok_or_else(|| CliError::runtime("--json 需要一个 JSON 对象"))?;
                model::config_set_json_values_with_pack_dir(&mut settings, object, pack_dir)
                    .map_err(CliError::runtime)?
            } else {
                model::config_set_values_with_pack_dir(&mut settings, &pairs, pack_dir)
                    .map_err(CliError::runtime)?
            };
            settings.save_to(path).map_err(CliError::runtime)?;
            Ok(json!({
                "updated": updated,
                "path": path.display().to_string(),
            }))
        }
        ConfigCmd::Unset { key } => {
            model::config_unset_at(path, &key).map_err(CliError::runtime)?;
            let settings = AppSettings::load_from_with_pack_dir(path, pack_dir);
            let value = model::config_get_value(&settings, &key).map_err(CliError::runtime)?;
            Ok(json!({
                "key": key,
                "unset": true,
                "effective_value": value,
                "path": path.display().to_string(),
            }))
        }
        ConfigCmd::Reset { yes, keep } => {
            require_yes(yes, "重置配置")?;
            let current = AppSettings::load_from_with_pack_dir(path, pack_dir);
            let current_map = model::config_values(&current).map_err(CliError::runtime)?;
            let mut next_map =
                model::config_values(&AppSettings::default()).map_err(CliError::runtime)?;
            for key in &keep {
                let value = current_map
                    .get(key)
                    .cloned()
                    .ok_or_else(|| CliError::runtime(format!("未知配置项：{key}")))?;
                next_map.insert(key.clone(), value);
            }
            let mut next: AppSettings = serde_json::from_value(Value::Object(next_map))
                .map_err(|error| CliError::runtime(format!("无法构造默认配置：{error}")))?;
            next.normalize_with_pack_dir(pack_dir);
            next.save_to(path).map_err(CliError::runtime)?;
            let values = model::config_values(&next).map_err(CliError::runtime)?;
            Ok(json!({
                "path": path.display().to_string(),
                "kept": keep,
                "reset": true,
                "values": values,
            }))
        }
        ConfigCmd::Fonts => {
            let fonts = model::load_system_fonts();
            Ok(json!({"fonts": fonts}))
        }
    }
}
