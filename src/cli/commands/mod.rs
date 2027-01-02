pub(crate) mod backend;
pub(crate) mod clean;
pub(crate) mod config;
pub(crate) mod diagnostics;
pub(crate) mod gacha;
pub(crate) mod game;
pub(crate) mod kurobbs;
pub(crate) mod resource;
pub(crate) mod runtime;
pub(crate) mod server;
pub(crate) mod stats;
pub(crate) mod status;
pub(crate) mod wallpaper;

use serde_json::Value;

use super::output::CliIo;
use super::types::{CliError, Command, Global};

pub(crate) fn execute(global: Global, command: Command, io: &CliIo<'_>) -> Result<Value, CliError> {
    match command {
        Command::Status => status::execute_status(&global),
        Command::Stats => stats::execute_stats(),
        Command::Game(command) => game::execute_game(&global, command, io),
        Command::Runtime(command) => runtime::execute_runtime(&global, command, io),
        Command::Resource(command) => resource::execute_resource(&global, command, io),
        Command::Clean(command) => clean::execute_clean(&global, command, io),
        Command::Server(command) => server::execute_server(&global, command, io),
        Command::Config(command) => config::run_config_at_with_pack_dir(
            command,
            &global.settings_path(),
            &global.wallpaper_dir(),
        ),
        Command::Wallpaper(command) => wallpaper::execute_wallpaper(&global, command, io),
        Command::Backend(command) => backend::execute_backend(&global, command, io),
        Command::Kurobbs(command) => kurobbs::execute_kurobbs(&global, command, io),
        Command::Gacha(command) => gacha::execute_gacha(&global, command, io),
        Command::Doctor => diagnostics::execute_doctor(&global),
        Command::Paths { open, target } => {
            diagnostics::execute_paths(&global, open, target.as_deref())
        }
        Command::SelfUpdate { check: _ } => diagnostics::execute_self_update(),
    }
}
