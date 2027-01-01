use serde_json::{Value, json};

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, backend_error, load_settings, require_yes, resolve_game_dir, run_backend_op,
    spawn_backend,
};
use super::super::types::{CliError, Global, ServerCmd};
use crate::model;

pub(crate) fn execute_server(
    global: &Global,
    command: ServerCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        ServerCmd::List => Ok(json!({
            "servers": model::SERVERS.iter().map(|server| json!({
                "key": server.key,
                "name": server.name,
            })).collect::<Vec<_>>(),
        })),
        ServerCmd::Switch {
            server,
            force_sync,
            force,
            cache_mode,
            yes,
        } => {
            require_yes(yes, "切换服务器")?;
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let server_name = server.clone();
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.checkout(&game_dir, &server, force_sync, force, cache_mode.as_deref())
            })?;
            let result = result.map_err(backend_error)?;
            Ok(json!({"server": server_name, "result": result}))
        }
    }
}
