use serde_json::{Value, json};

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, backend_error, load_settings, require_yes, resolve_game_dir, run_backend_op,
    spawn_backend,
};
use super::super::types::{CleanCmd, CliError, Global};
use crate::model;
use crate::ops;

pub(crate) fn execute_clean(
    global: &Global,
    command: CleanCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    if let CleanCmd::Delete { yes: false, .. } = &command {
        require_yes(false, "清理删除")?;
    }
    let settings = load_settings(global);
    let client = spawn_backend()?;
    let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
    match command {
        CleanCmd::List => client.clean_list(&game_dir).map_err(backend_error),
        CleanCmd::Delete { keys, .. } => {
            let list = client.clean_list(&game_dir).map_err(backend_error)?;
            let categories = model::parse_clean_categories(&list).map_err(CliError::runtime)?;
            let targets =
                ops::resolve_clean_targets(&categories, &keys).map_err(CliError::runtime)?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                ops::delete_clean_targets(&client, &game_dir, &targets)
            })?;
            let result = result.map_err(backend_error)?;
            Ok(json!({
                "deleted_targets": result.get("deleted").cloned().unwrap_or(json!(0)),
                "target_keys": keys,
            }))
        }
    }
}
