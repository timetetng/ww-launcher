use serde_json::{Value, json};

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, configured_game_dir, load_settings, resolve_game_dir, resolve_optional_game_dir,
    runtime_json, spawn_backend,
};
use super::super::types::{CliError, Global, RuntimeCmd};
use crate::runtime::{self, SetupOptions};

pub(crate) fn execute_runtime(
    global: &Global,
    command: RuntimeCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let settings = load_settings(global);
    match command {
        RuntimeCmd::Status => {
            let client = if configured_game_dir(&settings, global).is_none() {
                spawn_backend().ok()
            } else {
                None
            };
            let game_dir = resolve_optional_game_dir(&settings, global, client.as_ref());
            let status = runtime::status(&settings, game_dir.as_deref());
            Ok(runtime_json(&status))
        }
        RuntimeCmd::Install {
            proton,
            check,
            no_install,
            rebuild,
            yes,
        } => {
            if rebuild && !yes {
                return Err(CliError::usage("runtime install --rebuild 需要 --yes 确认"));
            }
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let token = CancelToken::new();
            let options = SetupOptions {
                proton_override: proton,
                yes,
                no_install,
                check_only: check,
                rebuild,
                cancel: Some(token.flag().clone()),
            };
            let mut log = |line: String| io.log("info", &line);
            let outcome = runtime::setup_runtime(&settings, &game_dir, &options, &mut log)
                .map_err(CliError::runtime)?;
            Ok(json!({
                "game_dir": game_dir.display().to_string(),
                "proton_version": outcome.proton_version,
                "proton_dir": outcome.proton_dir.as_ref().map(|path| path.display().to_string()),
                "prefix_dir": outcome.prefix_dir.display().to_string(),
            }))
        }
    }
}
