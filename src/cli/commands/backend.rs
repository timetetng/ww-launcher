use std::path::Path;

use serde_json::{json, Value};
use ww_launcher::managed;

use super::super::output::CliIo;
use super::super::commands::diagnostics::execute_backend_doctor;
use super::super::support::{
    CancelToken, backend_error, configured_game_dir, load_settings, parse_backend_config_value,
    require_yes, run_backend_op, spawn_backend,
};
use super::super::types::{BackendCmd, BackendConfigCmd, CliError, Global};
use crate::model::UpdateCheck;

pub(crate) fn execute_backend(
    global: &Global,
    command: BackendCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        BackendCmd::Version => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = configured_game_dir(&settings, global);
            let value = client
                .check_updates(game_dir.as_deref())
                .map_err(backend_error)?;
            let check = UpdateCheck::from_value(&value).map_err(CliError::runtime)?;
            Ok(json!({
                "version": check.tool_version,
                "latest_version": check.latest_tool_version,
                "update_available": check.tool_update_available,
            }))
        }
        BackendCmd::Ping => {
            let program = managed::resolve_ww_program();
            let client = spawn_backend()?;
            let response = client.ping().map_err(backend_error)?;
            Ok(json!({
                "program": program,
                "is_managed": managed::is_managed(Path::new(&program)),
                "response": response,
            }))
        }
        BackendCmd::Update { yes } => {
            require_yes(yes, "更新 ww-manager")?;
            let settings = load_settings(global);
            let program = managed::resolve_ww_program();
            if managed::is_managed(Path::new(&program)) {
                let config = managed::UpdateConfig::from_settings(
                    &settings.update_channel,
                    &settings.update_github_mirror,
                    &settings.update_pypi_mirror,
                );
                let token = CancelToken::new();
                let mut log = |level: &'static str, message: String| {
                    io.log(level, &message);
                };
                let version = managed::update(token.flag().as_ref(), &config, &mut log)
                    .map_err(CliError::runtime)?;
                return Ok(json!({
                    "success": true,
                    "method": "managed",
                    "version": version,
                }));
            }
            let client = spawn_backend()?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), |client| {
                client.update()
            })?;
            result.map_err(backend_error)
        }
        BackendCmd::Install { yes } => {
            require_yes(yes, "安装托管 ww-manager 后端")?;
            let settings = load_settings(global);
            let config = managed::UpdateConfig::from_settings(
                &settings.update_channel,
                &settings.update_github_mirror,
                &settings.update_pypi_mirror,
            );
            let token = CancelToken::new();
            let mut log = |level: &'static str, message: String| {
                io.log(level, &message);
            };
            let version = managed::install(token.flag().as_ref(), &config, &mut log)
                .map_err(CliError::runtime)?;
            Ok(json!({
                "success": true,
                "method": "managed",
                "version": version,
            }))
        }
        BackendCmd::Doctor => execute_backend_doctor(global),
        BackendCmd::Config(command) => {
            let client = spawn_backend()?;
            match command {
                BackendConfigCmd::List => client.config_list().map_err(backend_error),
                BackendConfigCmd::Get { key } => client.config_get(&key).map_err(backend_error),
                BackendConfigCmd::Set { key, value } => {
                    let value = parse_backend_config_value(&value);
                    client.config_set(&key, value).map_err(backend_error)
                }
                BackendConfigCmd::Unset { key } => client.config_unset(&key).map_err(backend_error),
            }
        }
    }
}
