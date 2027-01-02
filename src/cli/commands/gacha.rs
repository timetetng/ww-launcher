use serde_json::{Value, json};
use ww_launcher::gacha::cache::{GachaCache, load_cache};
use ww_launcher::gacha::service::{default_cache_path, import_file, sync_url};
use ww_launcher::gacha::stats::summarize;

use super::super::output::CliIo;
use super::super::support::{load_settings, resolve_game_dir, spawn_backend};
use super::super::types::{CliError, GachaCmd, Global};
use crate::model::LogLookup;
use crate::runtime;

pub(crate) fn execute_gacha(
    global: &Global,
    command: GachaCmd,
    _io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let cache_path = default_cache_path();
    match command {
        GachaCmd::Import { file } => {
            let path = runtime::expand_home(&file);
            let outcome = import_file(&path, &cache_path)
                .map_err(|error| CliError::runtime(error.to_string()))?;
            Ok(json!({
                "cache": cache_path.display().to_string(),
                "format": outcome.format.as_str(),
                "uid": outcome.uid,
                "added": outcome.added,
                "total": outcome.total,
            }))
        }
        GachaCmd::Url { url } => {
            let outcome = sync_url(&cache_path, &url)
                .map_err(|error| CliError::runtime(error.to_string()))?;
            Ok(json!({
                "cache": cache_path.display().to_string(),
                "uid": outcome.uid,
                "added": outcome.added,
                "total": outcome.total,
                "pools_with_records": outcome.pools_with_records,
            }))
        }
        GachaCmd::Sync => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let value = client
                .log(&game_dir)
                .map_err(super::super::support::backend_error)?;
            let lookup = LogLookup::from_value(&value).map_err(CliError::runtime)?;
            let url = lookup.url.unwrap_or_default();
            if !lookup.found || url.trim().is_empty() {
                let reason = lookup.reason.as_deref().unwrap_or("未找到日志链接");
                return Err(CliError::runtime(format!(
                    "未在游戏日志中找到抽卡记录链接：{reason}"
                )));
            }
            let outcome = sync_url(&cache_path, &url)
                .map_err(|error| CliError::runtime(error.to_string()))?;
            Ok(json!({
                "cache": cache_path.display().to_string(),
                "found": true,
                "uid": outcome.uid,
                "added": outcome.added,
                "total": outcome.total,
                "pools_with_records": outcome.pools_with_records,
            }))
        }
        GachaCmd::Stats => {
            let exists = cache_path.exists();
            let cache = if exists {
                load_cache(&cache_path).map_err(|error| CliError::runtime(error.to_string()))?
            } else {
                GachaCache::default()
            };
            let summary = summarize(&cache.data);
            let mut value = serde_json::to_value(&summary)
                .map_err(|error| CliError::runtime(error.to_string()))?;
            if let Some(object) = value.as_object_mut() {
                object.insert(
                    "path".into(),
                    Value::String(cache_path.display().to_string()),
                );
                object.insert("exists".into(), Value::Bool(exists));
                object.insert("uid".into(), Value::String(cache.uid.clone()));
                object.insert("data_time".into(), Value::String(cache.data_time.clone()));
            }
            Ok(value)
        }
    }
}
