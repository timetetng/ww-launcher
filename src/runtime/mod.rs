use std::env;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::{Child, ExitStatus};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};
#[cfg(target_os = "linux")]
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::model::AppSettings;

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

mod common;

#[cfg(target_os = "linux")]
mod paths;
#[cfg(target_os = "linux")]
mod prefix;
#[cfg(target_os = "linux")]
mod process;
#[cfg(target_os = "linux")]
mod proton;
#[cfg(target_os = "linux")]
#[cfg(test)]
mod tests;
#[cfg(target_os = "windows")]
mod windows;

pub(crate) use crate::config_parse::{parse_env_vars, parse_resolution, shell_split};
pub(crate) use common::*;

#[cfg(target_os = "linux")]
pub(crate) use paths::*;
#[cfg(target_os = "linux")]
pub(crate) use prefix::*;
#[cfg(target_os = "linux")]
pub(crate) use process::*;
#[cfg(target_os = "linux")]
pub(crate) use proton::*;

#[cfg(target_os = "windows")]
pub(crate) use windows::*;
