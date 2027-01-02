#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Isolated environment for one test: temporary home, config, game dir and
/// a non-existent backend program so no real backend process can start.
pub struct TestEnv {
    pub root: PathBuf,
    pub home: PathBuf,
    pub config_dir: PathBuf,
    pub config: PathBuf,
    pub game_dir: PathBuf,
    pub linux_home: PathBuf,
    pub backend_dir: PathBuf,
    pub missing_ww: PathBuf,
}

impl TestEnv {
    pub fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before unix epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "ww-launcher-cli-{label}-{}-{nanos}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        let home = root.join("home");
        let config_dir = root.join("config");
        let config = config_dir.join("settings.json");
        let game_dir = root.join("game");
        let linux_home = root.join("ww-linux");
        let backend_dir = root.join("backend");
        let missing_ww = root.join("no-such-ww");
        for dir in [&home, &config_dir, &game_dir] {
            fs::create_dir_all(dir).expect("create test directory");
        }
        Self {
            root,
            home,
            config_dir,
            config,
            game_dir,
            linux_home,
            backend_dir,
            missing_ww,
        }
    }

    pub fn command(&self, args: &[&str]) -> Command {
        self.command_with_env_config(&self.config, args)
    }

    pub fn command_with_env_config(&self, env_config: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ww-launcher"));
        command
            .args(args)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local").join("share"))
            .env("XDG_CACHE_HOME", self.home.join(".cache"))
            .env("WW_LAUNCHER_CONFIG", env_config)
            .env("WW_LAUNCHER_WW", &self.missing_ww)
            .env("WW_LAUNCHER_BACKEND_DIR", &self.backend_dir)
            .env("WW_LINUX_HOME", &self.linux_home)
            .stdin(Stdio::null());
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_with_env_config(&self.config, args)
    }

    pub fn run_with_env_config(&self, env_config: &Path, args: &[&str]) -> Output {
        self.command_with_env_config(env_config, args)
            .output()
            .expect("run ww-launcher binary")
    }

    pub fn run_json(&self, args: &[&str]) -> (Value, Output) {
        self.run_json_with_env_config(&self.config, args)
    }

    pub fn run_json_with_env_config(&self, env_config: &Path, args: &[&str]) -> (Value, Output) {
        let output = self.run_with_env_config(env_config, args);
        let value = parse_json(&output);
        (value, output)
    }

    pub fn checkpoint_path(&self) -> PathBuf {
        self.config_dir.join("download-checkpoint.json")
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn assert_code(output: &Output, code: i32) {
    let actual = output.status.code();
    assert_eq!(
        actual,
        Some(code),
        "unexpected exit code\nstdout:\n{}\nstderr:\n{}",
        text(&output.stdout),
        text(&output.stderr)
    );
}

/// Parses stdout as exactly one JSON value and checks there is no extra output.
pub fn parse_json(output: &Output) -> Value {
    let stdout = text(&output.stdout);
    let trimmed = stdout.trim();
    assert!(!trimmed.is_empty(), "stdout is empty");
    assert_eq!(
        trimmed.lines().count(),
        1,
        "stdout should contain a single JSON line:\n{stdout}"
    );
    serde_json::from_str(trimmed)
        .unwrap_or_else(|error| panic!("invalid JSON on stdout: {error}\n{stdout}"))
}

pub fn assert_success(value: &Value, command: &str) {
    assert_eq!(value["ok"], Value::Bool(true), "payload: {value}");
    assert_eq!(value["command"], Value::String(command.to_string()));
}

pub fn assert_usage_error(value: &Value, command: &str) {
    assert_eq!(value["ok"], Value::Bool(false), "payload: {value}");
    assert_eq!(value["command"], Value::String(command.to_string()));
    assert_eq!(value["kind"], Value::String("usage".into()));
    assert!(value["error"].as_str().is_some_and(|text| !text.is_empty()));
}

pub fn assert_runtime_error(value: &Value, command: &str) {
    assert_eq!(value["ok"], Value::Bool(false), "payload: {value}");
    assert_eq!(value["command"], Value::String(command.to_string()));
    assert_eq!(value["kind"], Value::String("runtime".into()));
    assert!(value["error"].as_str().is_some_and(|text| !text.is_empty()));
}

pub fn json_strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("expected JSON array")
        .iter()
        .map(|item| item.as_str().expect("expected JSON string").to_string())
        .collect()
}

pub fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).expect("canonicalize path")
}
