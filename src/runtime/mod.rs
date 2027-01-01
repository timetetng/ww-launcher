use std::env;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::model::AppSettings;

const DWPROTON_RELEASE_API: &str =
    "https://dawn.wine/api/v1/repos/dawn-winery/dwproton/releases/latest";
const DWPROTON_DOWNLOAD_BASE: &str = "https://dawn.wine/dawn-winery/dwproton/releases/download";
const DWPROTON_FALLBACK_VERSION: &str = "11.0-17";
const DEFAULT_MANGOHUD_CONFIG: &str = "fps,frametime,gpu_temp,cpu_temp";
const DEFAULT_GAMESCOPE_ARGS: &str = "-W 1920 -H 1080 -f -F fsr";

unsafe extern "C" {
    fn setsid() -> i32;
    fn kill(pid: i32, signal: i32) -> i32;
}

const SIGTERM: i32 = 15;
const SIGKILL: i32 = 9;

#[derive(Clone, Debug, Default)]
pub struct RuntimeStatus {
    pub proton_version: Option<String>,
    pub proton_dir: Option<PathBuf>,
    pub prefix_dir: PathBuf,
    pub prefix_ready: bool,
    pub game_dir: Option<PathBuf>,
    pub game_exists: bool,
    pub game_exe_exists: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SetupOptions {
    pub proton_override: Option<String>,
    pub yes: bool,
    pub no_install: bool,
    pub check_only: bool,
    pub rebuild: bool,
    pub cancel: Option<Arc<AtomicBool>>,
}

#[derive(Clone, Debug)]
pub struct SetupOutcome {
    pub proton_version: Option<String>,
    pub proton_dir: Option<PathBuf>,
    pub prefix_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub struct LaunchInfo {
    pub pid: u32,
    pub mode: String,
    pub program: String,
    pub game_dir: PathBuf,
    pub log_path: PathBuf,
    pub tier: Option<String>,
}

mod paths;
mod prefix;
mod process;
mod proton;
#[cfg(test)]
mod tests;

pub(crate) use crate::config_parse::{parse_env_vars, parse_resolution, shell_split};
pub(crate) use paths::*;
pub(crate) use prefix::*;
pub(crate) use process::*;
pub(crate) use proton::*;
