use serde_json::Value;

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, backend_error, load_settings, require_yes, resolve_game_dir, run_backend_op,
    spawn_backend,
};
use super::super::types::{CliError, Global, ResourceCmd};
use crate::model::ResourceTier;
use crate::ops;

pub(crate) fn execute_resource(
    global: &Global,
    command: ResourceCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    if let ResourceCmd::Remove { yes, .. } = &command {
        require_yes(*yes, "移除资源包")?;
    }
    let settings = load_settings(global);
    let client = spawn_backend()?;
    let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
    match command {
        ResourceCmd::List => client.resource_list(&game_dir).map_err(backend_error),
        ResourceCmd::Install {
            tier,
            force,
            force_md5,
            config_url,
        } => {
            let list = client.resource_list(&game_dir).map_err(backend_error)?;
            let resources = ResourceTier::from_values(&list).map_err(CliError::runtime)?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                ops::install_resource(
                    &client,
                    &game_dir,
                    &tier,
                    Some(&resources),
                    force,
                    force_md5,
                    config_url.as_deref(),
                )
            })?;
            result.map_err(backend_error)
        }
        ResourceCmd::Use { tier } => {
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.resource_use(&game_dir, &tier)
            })?;
            result.map_err(backend_error)
        }
        ResourceCmd::Remove { tier, .. } => {
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.resource_remove(&game_dir, &tier, true)
            })?;
            result.map_err(backend_error)
        }
    }
}
