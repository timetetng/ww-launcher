use std::path::PathBuf;

use serde_json::{Value, json};

use crate::model::RealStatus;
use crate::runtime;

use super::super::support::{
    backend_error, load_pending, load_settings, pending_json, resolve_optional_game_dir,
    resource_json, runtime_json, spawn_backend,
};
use super::super::types::{CliError, Global};

pub(crate) fn execute_status(global: &Global) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let client = spawn_backend()?;
    let mut game_dir = resolve_optional_game_dir(&settings, global, Some(&client));
    let status_value = client.status(game_dir.as_deref()).map_err(backend_error)?;
    let status = RealStatus::from_value(&status_value).map_err(CliError::runtime)?;
    if game_dir.is_none() {
        game_dir = status
            .game_dir
            .as_deref()
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from);
    }
    let resources_value = match &game_dir {
        Some(path) => Some(client.resource_list(path).map_err(backend_error)?),
        None => None,
    };
    let resources = resource_json(resources_value.as_ref())?;
    let runtime_status = runtime::status(&settings, game_dir.as_deref());
    let running = game_dir
        .as_deref()
        .is_some_and(|path| runtime::game_running(path, &settings));
    Ok(json!({
        "game_dir": game_dir.as_ref().map(|path| path.display().to_string()),
        "server": status.server,
        "game_version": status.game_version,
        "active_tier": status.active_tier,
        "running": running,
        "backend": {
            "version": status.tool_version,
            "latest_version": status.latest_tool_version,
            "update_available": status.update_available,
        },
        "runtime": runtime_json(&runtime_status),
        "resources": resources,
        "disk_free_bytes": status.disk_free_bytes,
        "cache_bytes": status.cache_bytes,
        "incomplete": status.incomplete,
        "pending_download": pending_json(load_pending(global)),
    }))
}
