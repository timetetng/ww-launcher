use std::cell::RefCell;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};
use ww_launcher::managed;

use crate::about;
use crate::model::{
    self, AppSettings, ConfigSnapshot, LogLookup, RealStatus, ResourceTier, UpdateCheck,
    game_path_from,
};
use crate::ops;
use crate::runtime::{self, SetupOptions};
use crate::transfer;
use crate::wallpaper;

const HELP: &str = r#"ww-launcher - 鸣潮 · 潮汐驾驶台

用法：
  ww-launcher                              启动图形界面
  ww-launcher [--json] [--game-dir PATH] [--config PATH] <命令> [选项]

全局选项（必须写在子命令之前）：
  --json               stdout 只输出单个结构化 JSON；进度与日志以 JSON Lines 写入 stderr
  --game-dir PATH      覆盖本次命令使用的游戏目录
  --config PATH        覆盖本次命令读取的 settings.json 路径
  -h, --help           显示帮助
  -V, --version        显示启动器版本

状态：
  status               汇总服务器/游戏、运行环境、运行状态、版本、资源档位与待下载检查点

游戏：
  game launch [--tier sd|hd|uhd]
  game stop --yes
  game running
  game log [--tail N]                  读取本地游戏日志文件
  game gacha                           通过后端 log RPC 查找抽卡记录链接
  game download [--server cn|bilibili|global] [--tier sd|hd|uhd] [--force]
  game sync [--new] [--recheck]
  game update [--check] [--yes]        检查并按状态执行游戏更新
  game pending                         查看待下载检查点
  game discard-pending --yes           丢弃待下载检查点
  game resume                          按检查点继续未完成的下载/校验

运行环境：
  runtime status
  runtime install [--check] [--proton VERSION] [--no-install] [--rebuild] [--yes]

资源：
  resource list
  resource install <tier> [--force] [--force-md5|--no-md5] [--config-url URL]
  resource use <tier>
  resource remove <tier> --yes

清理：
  clean list
  clean delete <key>... --yes

服务器：
  server list
  server switch <cn|bilibili|global> [--force-sync] [--force] [--cache-mode MODE] --yes

配置（启动器本机设置 settings.json）：
  config list
  config get <key>
  config set <key> <value>             设置单个配置项
  config set k=v [k=v ...]             批量设置并统一校验
  config set --json '{"key": value}'  用 JSON 对象批量设置
  config unset <key>
  config reset --yes [--keep a,b]      重置为默认（默认保留 game_dir）
  config fonts                         列出系统字体

壁纸：
  wallpaper status                     查看壁纸池与 available_keys
  wallpaper set <图片或目录> [--kind file|directory]
  wallpaper use <key|路径>             选择壁纸，支持 custom:<路径>、本地图片/目录、pack:ID、night/jade/amber
  wallpaper use --index N              按 available_keys 下标选择
  wallpaper source official|custom     切换壁纸来源（保留自定义路径）
  wallpaper remove --yes
  wallpaper pack status
  wallpaper pack install
  wallpaper pack remove --yes

后端（ww-manager）：
  backend version
  backend ping                         检查 ww-manager 是否响应
  backend update --yes
  backend install --yes                安装启动器托管的 ww-manager 后端
  backend config list|get <key>|set <key> <value>|unset <key>
  backend doctor                       输出后端与路径诊断信息

诊断与更新：
  doctor                               汇总环境、工具、路径、运行环境与后端诊断信息
  paths [--open [KEY]]                 输出 config/settings/wallpaper/backend/game/log 路径
  self-update [--check]                检查最新 Release，输出版本与更新地址（不下载）

示例：
  ww-launcher --json status
  ww-launcher wallpaper set ~/Pictures/ww.png
  ww-launcher wallpaper use custom:/home/me/Pictures/ww.png
  ww-launcher wallpaper use --index 0
  ww-launcher --config /tmp/settings.json config set wave_motion=false rotate_secs=30
  ww-launcher config set --json '{"wave_motion": false, "rotate_secs": 30}'
  ww-launcher config set env_vars 'FOO=bar; BAR=baz'
  ww-launcher backend config set language zh-CN
  ww-launcher game gacha --json
  ww-launcher game resume
  ww-launcher self-update --check --json

退出码：0 成功，1 运行失败，2 参数或用法错误。
破坏性操作需要显式 --yes；长命令响应 Ctrl-C 取消。命令不会弹出窗口或等待交互输入。
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Global {
    json: bool,
    game_dir: Option<String>,
    config: Option<String>,
}

impl Global {
    fn settings_path(&self) -> PathBuf {
        self.config
            .as_deref()
            .map(runtime::expand_home)
            .unwrap_or_else(model::settings_path)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Command {
    Status,
    Game(GameCmd),
    Runtime(RuntimeCmd),
    Resource(ResourceCmd),
    Clean(CleanCmd),
    Server(ServerCmd),
    Config(ConfigCmd),
    Wallpaper(WallpaperCmd),
    Backend(BackendCmd),
    Doctor,
    Paths { open: bool, target: Option<String> },
    SelfUpdate { check: bool },
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Game(GameCmd::Launch { .. }) => "game.launch",
            Self::Game(GameCmd::Stop { .. }) => "game.stop",
            Self::Game(GameCmd::Running) => "game.running",
            Self::Game(GameCmd::Log { .. }) => "game.log",
            Self::Game(GameCmd::Gacha) => "game.gacha",
            Self::Game(GameCmd::Download { .. }) => "game.download",
            Self::Game(GameCmd::Sync { .. }) => "game.sync",
            Self::Game(GameCmd::Update { .. }) => "game.update",
            Self::Game(GameCmd::Pending) => "game.pending",
            Self::Game(GameCmd::DiscardPending { .. }) => "game.discard-pending",
            Self::Game(GameCmd::Resume) => "game.resume",
            Self::Runtime(RuntimeCmd::Status) => "runtime.status",
            Self::Runtime(RuntimeCmd::Install { .. }) => "runtime.install",
            Self::Resource(ResourceCmd::List) => "resource.list",
            Self::Resource(ResourceCmd::Install { .. }) => "resource.install",
            Self::Resource(ResourceCmd::Use { .. }) => "resource.use",
            Self::Resource(ResourceCmd::Remove { .. }) => "resource.remove",
            Self::Clean(CleanCmd::List) => "clean.list",
            Self::Clean(CleanCmd::Delete { .. }) => "clean.delete",
            Self::Server(ServerCmd::List) => "server.list",
            Self::Server(ServerCmd::Switch { .. }) => "server.switch",
            Self::Config(ConfigCmd::List) => "config.list",
            Self::Config(ConfigCmd::Get { .. }) => "config.get",
            Self::Config(ConfigCmd::Set { .. }) => "config.set",
            Self::Config(ConfigCmd::Unset { .. }) => "config.unset",
            Self::Config(ConfigCmd::Reset { .. }) => "config.reset",
            Self::Config(ConfigCmd::Fonts) => "config.fonts",
            Self::Wallpaper(WallpaperCmd::Status) => "wallpaper.status",
            Self::Wallpaper(WallpaperCmd::Set { .. }) => "wallpaper.set",
            Self::Wallpaper(WallpaperCmd::Use { .. }) => "wallpaper.use",
            Self::Wallpaper(WallpaperCmd::Source { .. }) => "wallpaper.source",
            Self::Wallpaper(WallpaperCmd::Remove { .. }) => "wallpaper.remove",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Status)) => "wallpaper.pack.status",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Install)) => "wallpaper.pack.install",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Remove { .. })) => "wallpaper.pack.remove",
            Self::Backend(BackendCmd::Version) => "backend.version",
            Self::Backend(BackendCmd::Ping) => "backend.ping",
            Self::Backend(BackendCmd::Update { .. }) => "backend.update",
            Self::Backend(BackendCmd::Install { .. }) => "backend.install",
            Self::Backend(BackendCmd::Doctor) => "backend.doctor",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::List)) => "backend.config.list",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Get { .. })) => "backend.config.get",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Set { .. })) => "backend.config.set",
            Self::Backend(BackendCmd::Config(BackendConfigCmd::Unset { .. })) => {
                "backend.config.unset"
            }
            Self::Doctor => "doctor",
            Self::Paths { .. } => "paths",
            Self::SelfUpdate { .. } => "self-update",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum GameCmd {
    Launch {
        tier: Option<String>,
    },
    Stop {
        yes: bool,
    },
    Running,
    Log {
        tail: Option<usize>,
    },
    Gacha,
    Download {
        server: String,
        tier: String,
        force: bool,
    },
    Sync {
        new: bool,
        recheck: bool,
    },
    Update {
        check: bool,
        yes: bool,
    },
    Pending,
    DiscardPending {
        yes: bool,
    },
    Resume,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RuntimeCmd {
    Status,
    Install {
        proton: Option<String>,
        check: bool,
        no_install: bool,
        rebuild: bool,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ResourceCmd {
    List,
    Install {
        tier: String,
        force: bool,
        force_md5: Option<bool>,
        config_url: Option<String>,
    },
    Use {
        tier: String,
    },
    Remove {
        tier: String,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CleanCmd {
    List,
    Delete { keys: Vec<String>, yes: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ServerCmd {
    List,
    Switch {
        server: String,
        force_sync: bool,
        force: bool,
        cache_mode: Option<String>,
        yes: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfigCmd {
    List,
    Get {
        key: String,
    },
    Set {
        pairs: Vec<(String, String)>,
        json: Option<String>,
    },
    Unset {
        key: String,
    },
    Reset {
        yes: bool,
        keep: Vec<String>,
    },
    Fonts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WallpaperCmd {
    Status,
    Set {
        path: String,
        kind: Option<String>,
    },
    Use {
        key: Option<String>,
        index: Option<usize>,
    },
    Source {
        source: String,
    },
    Remove {
        yes: bool,
    },
    Pack(PackCmd),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PackCmd {
    Status,
    Install,
    Remove { yes: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BackendCmd {
    Version,
    Ping,
    Update { yes: bool },
    Install { yes: bool },
    Doctor,
    Config(BackendConfigCmd),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BackendConfigCmd {
    List,
    Get { key: String },
    Set { key: String, value: String },
    Unset { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Parsed {
    Help,
    Version,
    Run(Global, Command),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Usage,
    Runtime,
}

impl ErrorKind {
    fn code(self) -> u8 {
        match self {
            Self::Usage => 2,
            Self::Runtime => 1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Usage => "usage",
            Self::Runtime => "runtime",
        }
    }
}

#[derive(Debug)]
struct CliError {
    kind: ErrorKind,
    message: String,
}

impl CliError {
    fn usage(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Usage,
            message: message.into(),
        }
    }

    fn runtime(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Runtime,
            message: message.into(),
        }
    }
}

struct CliIo<'a> {
    json: bool,
    stdout: RefCell<&'a mut dyn Write>,
    stderr: RefCell<&'a mut dyn Write>,
}

impl<'a> CliIo<'a> {
    fn new(json: bool, stdout: &'a mut dyn Write, stderr: &'a mut dyn Write) -> Self {
        Self {
            json,
            stdout: RefCell::new(stdout),
            stderr: RefCell::new(stderr),
        }
    }

    fn outln(&self, text: &str) {
        let _ = writeln!(self.stdout.borrow_mut(), "{text}");
    }

    fn errln(&self, text: &str) {
        let _ = writeln!(self.stderr.borrow_mut(), "{text}");
    }

    fn log(&self, level: &str, message: &str) {
        if self.json {
            self.errln(&json!({"type": "log", "level": level, "message": message}).to_string());
        } else {
            self.errln(&format!("[{level}] {message}"));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn progress(
        &self,
        task_id: u64,
        kind: Option<&str>,
        label: &str,
        completed: f64,
        total: Option<f64>,
        speed: Option<f64>,
        state: &str,
    ) {
        if self.json {
            self.errln(
                &json!({
                    "type": "progress",
                    "task_id": task_id,
                    "kind": kind,
                    "label": label,
                    "completed": completed,
                    "total": total,
                    "speed": speed,
                    "state": state,
                })
                .to_string(),
            );
        } else {
            let total = total
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "?".into());
            let speed = speed
                .map(|v| format!("{v:.2}"))
                .unwrap_or_else(|| "-".into());
            self.errln(&format!(
                "progress task={task_id} kind={} label={label:?} completed={completed:.2} total={total} speed={speed} state={state}",
                kind.unwrap_or("")
            ));
        }
    }
}

pub fn run(args: Vec<String>) -> u8 {
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut stdout = stdout.lock();
    let mut stderr = stderr.lock();
    run_with_io(args, &mut stdout, &mut stderr)
}

pub fn run_with_io(args: Vec<String>, stdout: &mut dyn Write, stderr: &mut dyn Write) -> u8 {
    let wants_json = args.iter().any(|arg| arg == "--json");
    let mut io = CliIo::new(wants_json, stdout, stderr);
    let parsed = match parse_args(&args) {
        Ok(parsed) => parsed,
        Err(error) => {
            let command = args
                .iter()
                .find(|arg| !arg.starts_with('-'))
                .map(String::as_str)
                .unwrap_or("ww-launcher");
            emit_error(&io, command, &error);
            return error.kind.code();
        }
    };
    match parsed {
        Parsed::Help => {
            if io.json {
                let value = success_json("help", json!({"text": HELP.trim_end()}));
                io.outln(&value.to_string());
            } else {
                io.outln(HELP.trim_end());
            }
            0
        }
        Parsed::Version => {
            let version = env!("CARGO_PKG_VERSION");
            if io.json {
                let value = success_json("version", json!({"version": version}));
                io.outln(&value.to_string());
            } else {
                io.outln(&format!("ww-launcher {version}"));
            }
            0
        }
        Parsed::Run(global, command) => {
            io.json = global.json;
            match execute(global, command.clone(), &io) {
                Ok(data) => {
                    emit_success(&io, command.name(), data);
                    0
                }
                Err(error) => {
                    emit_error(&io, command.name(), &error);
                    error.kind.code()
                }
            }
        }
    }
}

fn success_json(command: &str, data: Value) -> Value {
    json!({"ok": true, "command": command, "data": data})
}

fn error_json(command: &str, error: &CliError) -> Value {
    json!({
        "ok": false,
        "command": command,
        "error": error.message,
        "kind": error.kind.label(),
    })
}

fn emit_success(io: &CliIo<'_>, command: &str, data: Value) {
    if io.json {
        io.outln(&success_json(command, data).to_string());
    } else {
        write_human(io, &data);
    }
}

fn emit_error(io: &CliIo<'_>, command: &str, error: &CliError) {
    if io.json {
        io.outln(&error_json(command, error).to_string());
    } else {
        io.errln(&format!("错误：{}", error.message));
    }
}

fn write_human(io: &CliIo<'_>, value: &Value) {
    let mut lines = Vec::new();
    collect_human(value, 0, &mut lines);
    if lines.is_empty() {
        io.outln("null");
        return;
    }
    for line in lines {
        io.outln(&line);
    }
}

fn collect_human(value: &Value, indent: usize, lines: &mut Vec<String>) {
    let pad = " ".repeat(indent);
    match value {
        Value::Object(map) if map.is_empty() => lines.push(format!("{pad}{{}}")),
        Value::Object(map) => {
            for (key, item) in map {
                match item {
                    Value::Object(_) | Value::Array(_) => {
                        lines.push(format!("{pad}{key}:"));
                        collect_human(item, indent + 2, lines);
                    }
                    _ => lines.push(format!("{pad}{key}: {}", scalar_text(item))),
                }
            }
        }
        Value::Array(items) if items.is_empty() => lines.push(format!("{pad}[]")),
        Value::Array(items) => {
            for item in items {
                match item {
                    Value::Object(_) | Value::Array(_) => {
                        lines.push(format!("{pad}-"));
                        collect_human(item, indent + 2, lines);
                    }
                    _ => lines.push(format!("{pad}- {}", scalar_text(item))),
                }
            }
        }
        other => lines.push(format!("{pad}{}", scalar_text(other))),
    }
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "未设置".into(),
        other => other.to_string(),
    }
}

fn parse_args(args: &[String]) -> Result<Parsed, CliError> {
    let mut json = false;
    let mut tokens = Vec::with_capacity(args.len());
    let mut arg_index = 0;
    while arg_index < args.len() {
        let arg = &args[arg_index];
        if arg == "--json" {
            let next_is_json_object = args
                .get(arg_index + 1)
                .is_some_and(|next| next.trim_start().starts_with('{'));
            if next_is_json_object {
                tokens.push(arg.clone());
            } else {
                json = true;
            }
        } else {
            tokens.push(arg.clone());
        }
        arg_index += 1;
    }
    if tokens.is_empty() {
        return Err(CliError::usage("缺少子命令"));
    }
    if tokens[0] == "help" || tokens.iter().any(|arg| arg == "--help" || arg == "-h") {
        return Ok(Parsed::Help);
    }
    if tokens[0] == "--version" || tokens[0] == "-V" {
        return Ok(Parsed::Version);
    }
    let mut game_dir = None;
    let mut config = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--game-dir" {
            index += 1;
            let value = tokens
                .get(index)
                .ok_or_else(|| CliError::usage("--game-dir 缺少路径"))?;
            game_dir = Some(value.clone());
            index += 1;
        } else if let Some(value) = token.strip_prefix("--game-dir=") {
            if value.is_empty() {
                return Err(CliError::usage("--game-dir 缺少路径"));
            }
            game_dir = Some(value.to_string());
            index += 1;
        } else if token == "--config" {
            index += 1;
            let value = tokens
                .get(index)
                .ok_or_else(|| CliError::usage("--config 缺少路径"))?;
            config = Some(value.clone());
            index += 1;
        } else if let Some(value) = token.strip_prefix("--config=") {
            if value.is_empty() {
                return Err(CliError::usage("--config 缺少路径"));
            }
            config = Some(value.to_string());
            index += 1;
        } else if token.starts_with('-') {
            return Err(CliError::usage(format!("未知全局选项：{token}")));
        } else {
            break;
        }
    }
    if index >= tokens.len() {
        return Err(CliError::usage("缺少子命令"));
    }
    let command = parse_command(&tokens[index..])?;
    Ok(Parsed::Run(
        Global {
            json,
            game_dir,
            config,
        },
        command,
    ))
}

fn parse_command(tokens: &[String]) -> Result<Command, CliError> {
    let name = tokens[0].as_str();
    let rest = &tokens[1..];
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(Command::Status)
        }
        "game" => Ok(Command::Game(parse_game(rest)?)),
        "runtime" => Ok(Command::Runtime(parse_runtime(rest)?)),
        "resource" => Ok(Command::Resource(parse_resource(rest)?)),
        "clean" => Ok(Command::Clean(parse_clean(rest)?)),
        "server" => Ok(Command::Server(parse_server(rest)?)),
        "config" => Ok(Command::Config(parse_config(rest)?)),
        "wallpaper" => Ok(Command::Wallpaper(parse_wallpaper(rest)?)),
        "backend" => Ok(Command::Backend(parse_backend(rest)?)),
        "doctor" => parse_doctor(rest),
        "paths" => Ok(parse_paths(rest)?),
        "self-update" => Ok(parse_self_update(rest)?),
        other => Err(CliError::usage(format!("未知子命令：{other}"))),
    }
}

fn parse_doctor(tokens: &[String]) -> Result<Command, CliError> {
    if let Some(extra) = tokens.first() {
        return Err(unexpected(extra));
    }
    Ok(Command::Doctor)
}

fn parse_paths(tokens: &[String]) -> Result<Command, CliError> {
    let mut open = false;
    let mut target = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        match token.as_str() {
            "--open" => {
                open = true;
                index += 1;
                if index < tokens.len() && !tokens[index].starts_with('-') && target.is_none() {
                    target = Some(tokens[index].clone());
                    index += 1;
                }
            }
            other => return Err(unexpected(other)),
        }
    }
    if target.is_some() && !open {
        return Err(CliError::usage("paths 指定目标时需要 --open"));
    }
    Ok(Command::Paths { open, target })
}

fn parse_self_update(tokens: &[String]) -> Result<Command, CliError> {
    let mut check = false;
    for arg in tokens {
        match arg.as_str() {
            "--check" => check = true,
            other => return Err(unexpected(other)),
        }
    }
    Ok(Command::SelfUpdate { check })
}

fn subcommand<'a>(
    tokens: &'a [String],
    command: &str,
) -> Result<(&'a str, &'a [String]), CliError> {
    let Some(name) = tokens.first() else {
        return Err(CliError::usage(format!("{command} 缺少子命令")));
    };
    Ok((name.as_str(), &tokens[1..]))
}

fn unexpected(token: &str) -> CliError {
    if token.starts_with('-') {
        CliError::usage(format!("未知选项：{token}"))
    } else {
        CliError::usage(format!("多余参数：{token}"))
    }
}

fn take_value(tokens: &[String], index: &mut usize, flag: &str) -> Result<String, CliError> {
    *index += 1;
    let value = tokens
        .get(*index)
        .ok_or_else(|| CliError::usage(format!("{flag} 缺少参数")))?;
    *index += 1;
    Ok(value.clone())
}

fn parse_tier(raw: &str) -> Result<String, CliError> {
    if model::tier_index(raw).is_some() {
        Ok(raw.to_ascii_lowercase())
    } else {
        Err(CliError::usage(format!(
            "无效画质档位：{raw}（可选 sd / hd / uhd）"
        )))
    }
}

fn parse_server_key(raw: &str) -> Result<String, CliError> {
    let normalized = raw.to_ascii_lowercase();
    if model::SERVERS.iter().any(|server| server.key == normalized) {
        Ok(normalized)
    } else {
        Err(CliError::usage(format!(
            "无效服务器：{raw}（可选 cn / bilibili / global）"
        )))
    }
}

fn parse_game(tokens: &[String]) -> Result<GameCmd, CliError> {
    let (name, rest) = subcommand(tokens, "game")?;
    match name {
        "launch" => {
            let mut tier = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--tier" => tier = Some(take_value(rest, &mut index, "--tier")?),
                    other => return Err(unexpected(other)),
                }
            }
            let tier = tier.map(|value| parse_tier(&value)).transpose()?;
            Ok(GameCmd::Launch { tier })
        }
        "stop" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Stop { yes })
        }
        "running" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Running)
        }
        "log" => {
            let mut tail = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--tail" => {
                        let raw = take_value(rest, &mut index, "--tail")?;
                        let count: usize = raw
                            .parse()
                            .map_err(|_| CliError::usage(format!("--tail 应为非负整数：{raw}")))?;
                        tail = Some(count);
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Log { tail })
        }
        "gacha" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Gacha)
        }
        "pending" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Pending)
        }
        "discard-pending" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::DiscardPending { yes })
        }
        "resume" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(GameCmd::Resume)
        }
        "download" => {
            let mut server = "cn".to_string();
            let mut tier = "HD".to_string();
            let mut force = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--server" => {
                        server = parse_server_key(&take_value(rest, &mut index, "--server")?)?
                    }
                    "--tier" => tier = parse_tier(&take_value(rest, &mut index, "--tier")?)?,
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Download {
                server,
                tier,
                force,
            })
        }
        "sync" => {
            let mut new = false;
            let mut recheck = false;
            for arg in rest {
                match arg.as_str() {
                    "--new" => new = true,
                    "--recheck" => recheck = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Sync { new, recheck })
        }
        "update" => {
            let mut check = false;
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--check" => check = true,
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(GameCmd::Update { check, yes })
        }
        other => Err(CliError::usage(format!("未知 game 子命令：{other}"))),
    }
}

fn parse_runtime(tokens: &[String]) -> Result<RuntimeCmd, CliError> {
    let (name, rest) = subcommand(tokens, "runtime")?;
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(RuntimeCmd::Status)
        }
        "install" => {
            let mut proton = None;
            let mut check = false;
            let mut no_install = false;
            let mut rebuild = false;
            let mut yes = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--proton" => proton = Some(take_value(rest, &mut index, "--proton")?),
                    "--check" => {
                        check = true;
                        index += 1;
                    }
                    "--no-install" => {
                        no_install = true;
                        index += 1;
                    }
                    "--rebuild" => {
                        rebuild = true;
                        index += 1;
                    }
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(RuntimeCmd::Install {
                proton,
                check,
                no_install,
                rebuild,
                yes,
            })
        }
        other => Err(CliError::usage(format!("未知 runtime 子命令：{other}"))),
    }
}

fn parse_resource(tokens: &[String]) -> Result<ResourceCmd, CliError> {
    let (name, rest) = subcommand(tokens, "resource")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ResourceCmd::List)
        }
        "install" => {
            let mut tier = None;
            let mut force = false;
            let mut force_md5 = None;
            let mut config_url = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    "--force-md5" => {
                        force_md5 = Some(true);
                        index += 1;
                    }
                    "--no-md5" => {
                        force_md5 = Some(false);
                        index += 1;
                    }
                    "--config-url" => {
                        config_url = Some(take_value(rest, &mut index, "--config-url")?)
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if tier.is_some() {
                            return Err(unexpected(value));
                        }
                        tier = Some(parse_tier(value)?);
                        index += 1;
                    }
                }
            }
            let tier = tier.ok_or_else(|| CliError::usage("resource install 缺少档位"))?;
            Ok(ResourceCmd::Install {
                tier,
                force,
                force_md5,
                config_url,
            })
        }
        "use" => {
            if rest.len() != 1 {
                return Err(CliError::usage("resource use 需要且只需要一个档位"));
            }
            Ok(ResourceCmd::Use {
                tier: parse_tier(&rest[0])?,
            })
        }
        "remove" => {
            let mut tier = None;
            let mut yes = false;
            for arg in rest {
                if arg == "--yes" {
                    yes = true;
                } else if arg.starts_with('-') || tier.is_some() {
                    return Err(unexpected(arg));
                } else {
                    tier = Some(parse_tier(arg)?);
                }
            }
            let tier = tier.ok_or_else(|| CliError::usage("resource remove 缺少档位"))?;
            Ok(ResourceCmd::Remove { tier, yes })
        }
        other => Err(CliError::usage(format!("未知 resource 子命令：{other}"))),
    }
}

fn parse_clean(tokens: &[String]) -> Result<CleanCmd, CliError> {
    let (name, rest) = subcommand(tokens, "clean")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(CleanCmd::List)
        }
        "delete" => {
            let mut keys = Vec::new();
            let mut yes = false;
            for arg in rest {
                if arg == "--yes" {
                    yes = true;
                } else if arg.starts_with('-') {
                    return Err(unexpected(arg));
                } else {
                    keys.push(arg.clone());
                }
            }
            if keys.is_empty() {
                return Err(CliError::usage("clean delete 需要至少一个清理项 key"));
            }
            Ok(CleanCmd::Delete { keys, yes })
        }
        other => Err(CliError::usage(format!("未知 clean 子命令：{other}"))),
    }
}

fn parse_server(tokens: &[String]) -> Result<ServerCmd, CliError> {
    let (name, rest) = subcommand(tokens, "server")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ServerCmd::List)
        }
        "switch" => {
            let mut server = None;
            let mut force_sync = false;
            let mut force = false;
            let mut cache_mode = None;
            let mut yes = false;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--force-sync" => {
                        force_sync = true;
                        index += 1;
                    }
                    "--force" => {
                        force = true;
                        index += 1;
                    }
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    "--cache-mode" => {
                        cache_mode = Some(take_value(rest, &mut index, "--cache-mode")?)
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if server.is_some() {
                            return Err(unexpected(value));
                        }
                        server = Some(parse_server_key(value)?);
                        index += 1;
                    }
                }
            }
            let server = server.ok_or_else(|| CliError::usage("server switch 缺少服务器"))?;
            Ok(ServerCmd::Switch {
                server,
                force_sync,
                force,
                cache_mode,
                yes,
            })
        }
        other => Err(CliError::usage(format!("未知 server 子命令：{other}"))),
    }
}

fn parse_config(tokens: &[String]) -> Result<ConfigCmd, CliError> {
    let (name, rest) = subcommand(tokens, "config")?;
    match name {
        "list" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ConfigCmd::List)
        }
        "get" => {
            if rest.len() != 1 {
                return Err(CliError::usage("config get 需要一个 key"));
            }
            Ok(ConfigCmd::Get {
                key: rest[0].clone(),
            })
        }
        "set" => parse_config_set(rest),
        "unset" => {
            if rest.len() != 1 {
                return Err(CliError::usage("config unset 需要一个 key"));
            }
            Ok(ConfigCmd::Unset {
                key: rest[0].clone(),
            })
        }
        "reset" => {
            let mut yes = false;
            let mut keep = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--yes" => {
                        yes = true;
                        index += 1;
                    }
                    "--keep" => {
                        let raw = take_value(rest, &mut index, "--keep")?;
                        let keys = raw
                            .split(',')
                            .map(str::trim)
                            .filter(|key| !key.is_empty())
                            .map(ToString::to_string)
                            .collect::<Vec<_>>();
                        keep = Some(keys);
                    }
                    other => return Err(unexpected(other)),
                }
            }
            Ok(ConfigCmd::Reset {
                yes,
                keep: keep.unwrap_or_else(|| vec!["game_dir".into()]),
            })
        }
        "fonts" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(ConfigCmd::Fonts)
        }
        other => Err(CliError::usage(format!("未知 config 子命令：{other}"))),
    }
}

fn parse_config_set(rest: &[String]) -> Result<ConfigCmd, CliError> {
    if rest.first().map(String::as_str) == Some("--json") {
        if rest.len() != 2 {
            return Err(CliError::usage("config set --json 需要一个 JSON 对象参数"));
        }
        return Ok(ConfigCmd::Set {
            pairs: Vec::new(),
            json: Some(rest[1].clone()),
        });
    }
    if rest.len() == 2 && !rest[0].contains('=') {
        return Ok(ConfigCmd::Set {
            pairs: vec![(rest[0].clone(), rest[1].clone())],
            json: None,
        });
    }
    if !rest.is_empty()
        && rest
            .iter()
            .all(|arg| !arg.starts_with('-') && arg.contains('='))
    {
        let mut pairs = Vec::with_capacity(rest.len());
        for arg in rest {
            let (key, value) = arg.split_once('=').unwrap();
            if key.trim().is_empty() {
                return Err(CliError::usage(format!(
                    "config set 配置项名不能为空：{arg}"
                )));
            }
            pairs.push((key.trim().to_string(), value.to_string()));
        }
        return Ok(ConfigCmd::Set { pairs, json: None });
    }
    Err(CliError::usage(
        "config set 需要 key 和 value，或 k=v [k=v ...]，或 --json '{...}'",
    ))
}

fn parse_wallpaper(tokens: &[String]) -> Result<WallpaperCmd, CliError> {
    let (name, rest) = subcommand(tokens, "wallpaper")?;
    match name {
        "status" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(WallpaperCmd::Status)
        }
        "set" => {
            let mut path = None;
            let mut kind = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--kind" => {
                        let value = take_value(rest, &mut index, "--kind")?;
                        if !matches!(value.as_str(), "file" | "directory") {
                            return Err(CliError::usage(format!(
                                "--kind 应为 file 或 directory：{value}"
                            )));
                        }
                        kind = Some(value);
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if path.is_some() {
                            return Err(unexpected(value));
                        }
                        path = Some(value.to_string());
                        index += 1;
                    }
                }
            }
            let path = path.ok_or_else(|| CliError::usage("wallpaper set 缺少图片或目录路径"))?;
            Ok(WallpaperCmd::Set { path, kind })
        }
        "use" => {
            let mut key = None;
            let mut index_value = None;
            let mut index = 0;
            while index < rest.len() {
                match rest[index].as_str() {
                    "--index" => {
                        let raw = take_value(rest, &mut index, "--index")?;
                        let parsed: usize = raw
                            .parse()
                            .map_err(|_| CliError::usage(format!("--index 应为非负整数：{raw}")))?;
                        index_value = Some(parsed);
                    }
                    value if value.starts_with('-') => return Err(unexpected(value)),
                    value => {
                        if key.is_some() {
                            return Err(unexpected(value));
                        }
                        key = Some(value.to_string());
                        index += 1;
                    }
                }
            }
            if key.is_some() == index_value.is_some() {
                return Err(CliError::usage(
                    "wallpaper use 需要壁纸 key 或 --index N（二选一）",
                ));
            }
            Ok(WallpaperCmd::Use {
                key,
                index: index_value,
            })
        }
        "source" => {
            if rest.len() != 1 {
                return Err(CliError::usage("wallpaper source 需要 official 或 custom"));
            }
            if !matches!(rest[0].as_str(), "official" | "custom") {
                return Err(CliError::usage(format!(
                    "无效壁纸来源：{}（可选 official / custom）",
                    rest[0]
                )));
            }
            Ok(WallpaperCmd::Source {
                source: rest[0].clone(),
            })
        }
        "remove" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(WallpaperCmd::Remove { yes })
        }
        "pack" => {
            let (pack, pack_rest) = subcommand(rest, "wallpaper pack")?;
            match pack {
                "status" => {
                    if !pack_rest.is_empty() {
                        return Err(unexpected(&pack_rest[0]));
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Status))
                }
                "install" => {
                    if !pack_rest.is_empty() {
                        return Err(unexpected(&pack_rest[0]));
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Install))
                }
                "remove" => {
                    let mut yes = false;
                    for arg in pack_rest {
                        match arg.as_str() {
                            "--yes" => yes = true,
                            other => return Err(unexpected(other)),
                        }
                    }
                    Ok(WallpaperCmd::Pack(PackCmd::Remove { yes }))
                }
                other => Err(CliError::usage(format!(
                    "未知 wallpaper pack 子命令：{other}"
                ))),
            }
        }
        other => Err(CliError::usage(format!("未知 wallpaper 子命令：{other}"))),
    }
}

fn parse_backend(tokens: &[String]) -> Result<BackendCmd, CliError> {
    let (name, rest) = subcommand(tokens, "backend")?;
    match name {
        "version" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Version)
        }
        "ping" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Ping)
        }
        "update" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(BackendCmd::Update { yes })
        }
        "install" => {
            let mut yes = false;
            for arg in rest {
                match arg.as_str() {
                    "--yes" => yes = true,
                    other => return Err(unexpected(other)),
                }
            }
            Ok(BackendCmd::Install { yes })
        }
        "doctor" => {
            if !rest.is_empty() {
                return Err(unexpected(&rest[0]));
            }
            Ok(BackendCmd::Doctor)
        }
        "config" => {
            let (config_name, config_rest) = subcommand(rest, "backend config")?;
            let command = match config_name {
                "list" => {
                    if !config_rest.is_empty() {
                        return Err(unexpected(&config_rest[0]));
                    }
                    BackendConfigCmd::List
                }
                "get" => {
                    if config_rest.len() != 1 {
                        return Err(CliError::usage("backend config get 需要一个 key"));
                    }
                    BackendConfigCmd::Get {
                        key: config_rest[0].clone(),
                    }
                }
                "set" => {
                    if config_rest.len() != 2 {
                        return Err(CliError::usage("backend config set 需要 key 和 value"));
                    }
                    BackendConfigCmd::Set {
                        key: config_rest[0].clone(),
                        value: config_rest[1].clone(),
                    }
                }
                "unset" => {
                    if config_rest.len() != 1 {
                        return Err(CliError::usage("backend config unset 需要一个 key"));
                    }
                    BackendConfigCmd::Unset {
                        key: config_rest[0].clone(),
                    }
                }
                other => {
                    return Err(CliError::usage(format!(
                        "未知 backend config 子命令：{other}"
                    )));
                }
            };
            Ok(BackendCmd::Config(command))
        }
        other => Err(CliError::usage(format!("未知 backend 子命令：{other}"))),
    }
}

fn backend_error(error: BackendError) -> CliError {
    CliError::runtime(model::friendly_error(&error))
}

fn spawn_backend() -> Result<BackendClient, CliError> {
    BackendClient::spawn(BackendConfig::default()).map_err(backend_error)
}

fn configured_game_dir(settings: &AppSettings, global: &Global) -> Option<PathBuf> {
    if let Some(raw) = &global.game_dir {
        return Some(runtime::expand_home(raw));
    }
    if !settings.game_dir.trim().is_empty() {
        return Some(PathBuf::from(settings.game_dir.trim()));
    }
    None
}

fn resolve_optional_game_dir(
    settings: &AppSettings,
    global: &Global,
    client: Option<&BackendClient>,
) -> Option<PathBuf> {
    if let Some(path) = configured_game_dir(settings, global) {
        return Some(path);
    }
    let client = client?;
    let value = client.config_list().ok()?;
    let config = ConfigSnapshot::from_value(&value).ok()?;
    game_path_from(settings, Some(&config))
}

fn resolve_game_dir(
    settings: &AppSettings,
    global: &Global,
    client: Option<&BackendClient>,
) -> Result<PathBuf, CliError> {
    resolve_optional_game_dir(settings, global, client).ok_or_else(|| {
        CliError::runtime("尚未设置游戏目录，请使用 --game-dir 指定或在配置中设置 game_dir")
    })
}

static CANCEL_PTR: AtomicPtr<AtomicBool> = AtomicPtr::new(std::ptr::null_mut());
static SIGNAL_INSTALLED: OnceLock<()> = OnceLock::new();

extern "C" fn handle_sigint(_signal: i32) {
    let pointer = CANCEL_PTR.load(Ordering::Relaxed);
    if !pointer.is_null() {
        // The pointer targets the AtomicBool kept alive by CancelToken.
        unsafe {
            (*pointer).store(true, Ordering::Relaxed);
        }
    }
}

unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
}

fn install_cancel_handler() {
    SIGNAL_INSTALLED.get_or_init(|| {
        // SIGINT = 2; handler only stores to an atomic flag.
        unsafe {
            signal(2, handle_sigint as *const () as usize);
        }
    });
}

struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    fn new() -> Self {
        install_cancel_handler();
        let flag = Arc::new(AtomicBool::new(false));
        CANCEL_PTR.store(Arc::as_ptr(&flag) as *mut AtomicBool, Ordering::SeqCst);
        Self { flag }
    }

    fn flag(&self) -> &Arc<AtomicBool> {
        &self.flag
    }
}

impl Drop for CancelToken {
    fn drop(&mut self) {
        CANCEL_PTR.store(std::ptr::null_mut(), Ordering::SeqCst);
    }
}

fn load_settings(global: &Global) -> AppSettings {
    AppSettings::load_from(&global.settings_path())
}

fn save_settings(global: &Global, settings: &AppSettings) -> Result<(), CliError> {
    settings
        .save_to(&global.settings_path())
        .map_err(CliError::runtime)
}

fn drain_backend_events(client: &BackendClient, io: &CliIo<'_>) {
    for event in client.drain_events() {
        match event {
            BackendEvent::Ready { .. } => {}
            BackendEvent::Log { level, message, .. } => io.log(&level, &message),
            BackendEvent::Progress {
                task_id,
                kind,
                label,
                completed,
                total,
                speed,
                state,
                ..
            } => io.progress(
                task_id,
                kind.as_deref(),
                &label,
                completed,
                total,
                speed,
                &state,
            ),
            BackendEvent::Disconnected { message } => {
                io.log("error", &format!("与 ww-manager 的连接已断开：{message}"));
            }
            BackendEvent::ProtocolError { message, .. } => {
                io.log("warning", &format!("协议警告：{message}"));
            }
        }
    }
}

fn run_backend_op<T, F>(
    client: &BackendClient,
    io: &CliIo<'_>,
    cancel: Option<&AtomicBool>,
    task: F,
) -> Result<T, CliError>
where
    T: Send + 'static,
    F: FnOnce(BackendClient) -> T + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let worker_client = client.clone();
    let handle = thread::spawn(move || {
        let _ = tx.send(task(worker_client));
    });
    let mut cancel_sent = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(result) => {
                drain_backend_events(client, io);
                let _ = handle.join();
                return Ok(result);
            }
            Err(RecvTimeoutError::Timeout) => {
                drain_backend_events(client, io);
                if let Some(flag) = cancel
                    && flag.load(Ordering::Relaxed)
                    && !cancel_sent
                {
                    cancel_sent = true;
                    let cancel_client = client.clone();
                    thread::spawn(move || {
                        let _ = cancel_client.cancel();
                    });
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                drain_backend_events(client, io);
                let _ = handle.join();
                return Err(CliError::runtime("后台操作线程异常退出"));
            }
        }
    }
}

fn runtime_json(status: &runtime::RuntimeStatus) -> Value {
    json!({
        "proton_version": status.proton_version,
        "proton_dir": status.proton_dir.as_ref().map(|path| path.display().to_string()),
        "prefix_dir": status.prefix_dir.display().to_string(),
        "prefix_ready": status.prefix_ready,
        "game_dir": status.game_dir.as_ref().map(|path| path.display().to_string()),
        "game_exists": status.game_exists,
        "game_exe_exists": status.game_exe_exists,
    })
}

fn resource_json(resources: Option<&Value>) -> Result<Vec<Value>, CliError> {
    let Some(value) = resources else {
        return Ok(Vec::new());
    };
    let tiers = ResourceTier::from_values(value).map_err(CliError::runtime)?;
    Ok(tiers
        .into_iter()
        .map(|tier| {
            json!({
                "tier": tier.tier,
                "state": tier.state,
                "present": tier.present,
                "active": tier.active,
            })
        })
        .collect())
}

fn pack_json(status: &wallpaper::WallpaperPackStatus) -> Value {
    json!({
        "dir": status.dir.display().to_string(),
        "installed_count": status.installed_count,
        "total_count": status.total_count,
        "complete": status.complete,
        "total_bytes": status.total_bytes,
        "installed_bytes": status.installed_bytes,
    })
}

fn pending_json(pending: Option<transfer::DownloadCheckpoint>) -> Value {
    match pending {
        Some(checkpoint) => serde_json::to_value(checkpoint).unwrap_or(Value::Null),
        None => Value::Null,
    }
}

fn checkpoint_path(global: &Global) -> PathBuf {
    transfer::checkpoint_path_for(&global.settings_path())
}

fn load_pending(global: &Global) -> Option<transfer::DownloadCheckpoint> {
    transfer::load_pending_at(&checkpoint_path(global))
}

fn discard_pending(global: &Global) -> Result<(), String> {
    transfer::discard_pending_at(&checkpoint_path(global))
}

fn wallpaper_status_json(settings: &AppSettings) -> Value {
    let pack = wallpaper::status();
    let images = wallpaper::collect_custom_images(
        settings.custom_wallpaper_kind.as_deref(),
        settings.custom_wallpaper_path.as_deref(),
    );
    let available_keys = ops::available_wallpaper_keys_for(settings, &pack);
    json!({
        "source": settings.wallpaper_source,
        "selected_key": settings.wallpaper,
        "custom": {
            "kind": settings.custom_wallpaper_kind,
            "path": settings.custom_wallpaper_path,
            "image_count": images.len(),
            "images": images.iter().map(|image| image.name.clone()).collect::<Vec<_>>(),
        },
        "pack": pack_json(&pack),
        "available_keys": available_keys,
    })
}

fn execute(global: Global, command: Command, io: &CliIo<'_>) -> Result<Value, CliError> {
    match command {
        Command::Status => execute_status(&global),
        Command::Game(command) => execute_game(&global, command, io),
        Command::Runtime(command) => execute_runtime(&global, command, io),
        Command::Resource(command) => execute_resource(&global, command, io),
        Command::Clean(command) => execute_clean(&global, command, io),
        Command::Server(command) => execute_server(&global, command, io),
        Command::Config(command) => run_config_at(command, &global.settings_path()),
        Command::Wallpaper(command) => execute_wallpaper(&global, command, io),
        Command::Backend(command) => execute_backend(&global, command, io),
        Command::Doctor => execute_doctor(&global),
        Command::Paths { open, target } => execute_paths(&global, open, target.as_deref()),
        Command::SelfUpdate { check: _ } => execute_self_update(),
    }
}

fn execute_status(global: &Global) -> Result<Value, CliError> {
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

fn execute_game(global: &Global, command: GameCmd, io: &CliIo<'_>) -> Result<Value, CliError> {
    match command {
        GameCmd::Launch { tier } => {
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else if tier.is_none() {
                spawn_backend().ok()
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let chosen_tier = if let Some(tier) = tier {
                Some(tier)
            } else if let Some(client) = client {
                let status = client
                    .status(Some(&game_dir))
                    .ok()
                    .and_then(|value| RealStatus::from_value(&value).ok());
                let resources = client
                    .resource_list(&game_dir)
                    .ok()
                    .and_then(|value| ResourceTier::from_values(&value).ok());
                ops::launch_tier(status.as_ref(), resources.as_deref())
            } else {
                None
            };
            let info = runtime::launch(&settings, &game_dir, chosen_tier.as_deref())
                .map_err(CliError::runtime)?;
            Ok(json!({
                "pid": info.pid,
                "mode": info.mode,
                "program": info.program,
                "game_dir": info.game_dir.display().to_string(),
                "log_path": info.log_path.display().to_string(),
                "tier": info.tier,
            }))
        }
        GameCmd::Stop { yes } => {
            require_yes(yes, "停止游戏")?;
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let stopped = runtime::stop_game(&game_dir, &settings).map_err(CliError::runtime)?;
            Ok(json!({
                "stopped_processes": stopped,
                "game_dir": game_dir.display().to_string(),
            }))
        }
        GameCmd::Running => {
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let running = runtime::game_running(&game_dir, &settings);
            Ok(json!({
                "running": running,
                "game_dir": game_dir.display().to_string(),
            }))
        }
        GameCmd::Log { tail } => {
            let path = runtime::game_log_path();
            let bytes = fs::read(&path).map_err(|error| {
                CliError::runtime(format!("无法读取游戏日志 {}：{error}", path.display()))
            })?;
            let content = String::from_utf8_lossy(&bytes);
            let lines: Vec<String> = content.lines().map(ToString::to_string).collect();
            let selected = match tail {
                Some(count) => {
                    let skip = lines.len().saturating_sub(count);
                    lines[skip..].to_vec()
                }
                None => lines,
            };
            Ok(json!({
                "path": path.display().to_string(),
                "lines": selected,
            }))
        }
        GameCmd::Gacha => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let value = client.log(&game_dir).map_err(backend_error)?;
            let lookup = LogLookup::from_value(&value).map_err(CliError::runtime)?;
            Ok(json!({
                "found": lookup.found,
                "url": lookup.url,
                "reason": lookup.reason,
            }))
        }
        GameCmd::Pending => {
            let pending = load_pending(global);
            Ok(json!({
                "pending": pending_json(pending),
                "path": checkpoint_path(global).display().to_string(),
            }))
        }
        GameCmd::DiscardPending { yes } => {
            require_yes(yes, "丢弃下载检查点")?;
            let had_pending = load_pending(global).is_some();
            discard_pending(global).map_err(CliError::runtime)?;
            Ok(json!({
                "discarded": true,
                "had_pending": had_pending,
                "path": checkpoint_path(global).display().to_string(),
            }))
        }
        GameCmd::Resume => {
            let pending =
                load_pending(global).ok_or_else(|| CliError::runtime("没有可继续的下载检查点"))?;
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let action = pending.action.clone();
            let target = pending.target.clone();
            let force_verify = pending.force_verify;
            let cache_mode = pending.cache_mode.clone();
            let task_action = action.clone();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                match task_action.as_str() {
                    "incremental-download" => {
                        client.incremental(&game_dir, "download", false, None, false)
                    }
                    "checkout" => match target.as_deref() {
                        Some(target) => client.checkout(
                            &game_dir,
                            target,
                            force_verify,
                            false,
                            cache_mode.as_deref(),
                        ),
                        None => Err(BackendError::Protocol(
                            "已保存的下载进度缺少目标服务器".into(),
                        )),
                    },
                    "sync" => client.sync(&game_dir, false, false, true),
                    _ => Err(BackendError::Protocol(
                        "已保存的下载类型不受支持，无法继续".into(),
                    )),
                }
            })?;
            let result = result.map_err(backend_error)?;
            let cleared = discard_pending(global).is_ok();
            Ok(json!({
                "action": action,
                "result": result,
                "pending_cleared": cleared,
            }))
        }
        GameCmd::Download {
            server,
            tier,
            force,
        } => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.download(&game_dir, &server, &tier, force)
            })?;
            result.map_err(backend_error)
        }
        GameCmd::Sync { new, recheck } => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.sync(&game_dir, false, new, recheck)
            })?;
            result.map_err(backend_error)
        }
        GameCmd::Update { check, yes } => {
            if !check && !yes {
                return Err(CliError::usage(
                    "game update 需要 --yes 确认（或使用 --check 仅检查）",
                ));
            }
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let check_value = client
                .check_updates(Some(&game_dir))
                .map_err(backend_error)?;
            let update = UpdateCheck::from_value(&check_value).map_err(CliError::runtime)?;
            let now = ops::unix_now();
            let decision = ops::game_update_plan(&update, now);
            let summary = json!({
                "update_available": update.game_update_available,
                "latest_version": update.game_latest_version,
                "package_cached": update.game_update_cached,
                "predownload_enabled": update.game_update_predownload,
                "release_kind": update.game_update_release_kind,
                "apply_policy": update.game_update_apply_policy,
                "maintenance_end_unix": update.maintenance_end,
                "status": match decision {
                    ops::GameUpdateDecision::NotAvailable => "up_to_date",
                    ops::GameUpdateDecision::Waiting => "waiting",
                    ops::GameUpdateDecision::Run(_) => "ready",
                },
                "action": match decision {
                    ops::GameUpdateDecision::Run(plan) => Some(plan.action()),
                    _ => None,
                },
            });
            if check {
                return Ok(summary);
            }
            let plan = match decision {
                ops::GameUpdateDecision::NotAvailable => {
                    let mut value = summary;
                    value["status"] = json!("up_to_date");
                    return Ok(value);
                }
                ops::GameUpdateDecision::Waiting => {
                    let mut value = summary;
                    value["status"] = json!("waiting");
                    return Ok(value);
                }
                ops::GameUpdateDecision::Run(plan) => plan,
            };
            let token = CancelToken::new();
            let (action, result) =
                run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                    ops::execute_game_update(&client, &game_dir, plan)
                })?;
            let result = result.map_err(backend_error)?;
            Ok(json!({
                "status": "done",
                "action": action,
                "latest_version": update.game_latest_version,
                "result": result,
            }))
        }
    }
}

fn require_yes(yes: bool, action: &str) -> Result<(), CliError> {
    if yes {
        Ok(())
    } else {
        Err(CliError::usage(format!("{action}需要显式 --yes 确认")))
    }
}

fn execute_runtime(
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
            let outcome = runtime::setup_linux(&settings, &game_dir, &options, &mut log)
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

fn execute_resource(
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

fn execute_clean(global: &Global, command: CleanCmd, io: &CliIo<'_>) -> Result<Value, CliError> {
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

fn execute_server(global: &Global, command: ServerCmd, io: &CliIo<'_>) -> Result<Value, CliError> {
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

fn run_config_at(command: ConfigCmd, path: &Path) -> Result<Value, CliError> {
    match command {
        ConfigCmd::List => {
            let settings = AppSettings::load_from(path);
            let values = model::config_values(&settings).map_err(CliError::runtime)?;
            Ok(json!({
                "path": path.display().to_string(),
                "values": values,
            }))
        }
        ConfigCmd::Get { key } => {
            let settings = AppSettings::load_from(path);
            let value = model::config_get_value(&settings, &key).map_err(CliError::runtime)?;
            Ok(json!({"key": key, "value": value}))
        }
        ConfigCmd::Set { pairs, json } => {
            let mut settings = AppSettings::load_from(path);
            if json.is_none() && pairs.len() == 1 {
                let (key, raw) = &pairs[0];
                let normalized =
                    model::config_set_value(&mut settings, key, raw).map_err(CliError::runtime)?;
                settings.save_to(path).map_err(CliError::runtime)?;
                return Ok(json!({
                    "key": key,
                    "value": normalized,
                    "path": path.display().to_string(),
                }));
            }
            let updated = if let Some(raw_json) = json {
                let value: Value = serde_json::from_str(&raw_json)
                    .map_err(|error| CliError::runtime(format!("--json 不是有效 JSON：{error}")))?;
                let object = value
                    .as_object()
                    .cloned()
                    .ok_or_else(|| CliError::runtime("--json 需要一个 JSON 对象"))?;
                model::config_set_json_values(&mut settings, object).map_err(CliError::runtime)?
            } else {
                model::config_set_values(&mut settings, &pairs).map_err(CliError::runtime)?
            };
            settings.save_to(path).map_err(CliError::runtime)?;
            Ok(json!({
                "updated": updated,
                "path": path.display().to_string(),
            }))
        }
        ConfigCmd::Unset { key } => {
            model::config_unset_at(path, &key).map_err(CliError::runtime)?;
            let settings = AppSettings::load_from(path);
            let value = model::config_get_value(&settings, &key).map_err(CliError::runtime)?;
            Ok(json!({
                "key": key,
                "unset": true,
                "effective_value": value,
                "path": path.display().to_string(),
            }))
        }
        ConfigCmd::Reset { yes, keep } => {
            require_yes(yes, "重置配置")?;
            let current = AppSettings::load_from(path);
            let current_map = model::config_values(&current).map_err(CliError::runtime)?;
            let mut next_map =
                model::config_values(&AppSettings::default()).map_err(CliError::runtime)?;
            for key in &keep {
                let value = current_map
                    .get(key)
                    .cloned()
                    .ok_or_else(|| CliError::runtime(format!("未知配置项：{key}")))?;
                next_map.insert(key.clone(), value);
            }
            let mut next: AppSettings = serde_json::from_value(Value::Object(next_map))
                .map_err(|error| CliError::runtime(format!("无法构造默认配置：{error}")))?;
            next.normalize();
            next.save_to(path).map_err(CliError::runtime)?;
            let values = model::config_values(&next).map_err(CliError::runtime)?;
            Ok(json!({
                "path": path.display().to_string(),
                "kept": keep,
                "reset": true,
                "values": values,
            }))
        }
        ConfigCmd::Fonts => {
            let fonts = model::load_system_fonts();
            Ok(json!({"fonts": fonts}))
        }
    }
}

fn configure_custom_wallpaper(
    global: &Global,
    path: &str,
    kind: Option<String>,
) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let kind = match kind {
        Some(kind) => kind,
        None => {
            let resolved = wallpaper::resolve_user_path(path);
            let canonical = fs::canonicalize(&resolved)
                .map_err(|_| CliError::runtime("找不到选择的图片或目录。"))?;
            if canonical.is_dir() {
                "directory".to_string()
            } else {
                "file".to_string()
            }
        }
    };
    let (mut next, images) =
        ops::prepare_custom_wallpaper(&settings, &kind, path).map_err(CliError::runtime)?;
    if let Some(first) = images.first() {
        next.wallpaper = Some(format!("custom:{}", first.path.display()));
    }
    save_settings(global, &next)?;
    Ok(json!({
        "source": next.wallpaper_source,
        "selected_key": next.wallpaper,
        "kind": next.custom_wallpaper_kind,
        "path": next.custom_wallpaper_path,
        "image_count": images.len(),
        "images": images.iter().map(|image| image.name.clone()).collect::<Vec<_>>(),
    }))
}

fn wallpaper_direct_path(key: &str) -> Option<String> {
    if matches!(key, "night" | "jade" | "amber") || key.starts_with("pack:") {
        return None;
    }
    let candidate = key.strip_prefix("custom:").unwrap_or(key).trim();
    if candidate.is_empty() {
        return None;
    }
    let resolved = wallpaper::resolve_user_path(candidate);
    let meta = fs::metadata(resolved).ok()?;
    (meta.is_file() || meta.is_dir()).then(|| candidate.to_string())
}

fn execute_wallpaper(
    global: &Global,
    command: WallpaperCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        WallpaperCmd::Status => Ok(wallpaper_status_json(&load_settings(global))),
        WallpaperCmd::Set { path, kind } => configure_custom_wallpaper(global, &path, kind),
        WallpaperCmd::Use { key, index } => {
            let mut settings = load_settings(global);
            let pack = wallpaper::status();
            let available = ops::available_wallpaper_keys_for(&settings, &pack);
            let key = match (key, index) {
                (Some(key), None) => {
                    if !available.iter().any(|candidate| candidate == &key)
                        && let Some(path) = wallpaper_direct_path(&key)
                    {
                        return configure_custom_wallpaper(global, &path, None);
                    }
                    key
                }
                (None, Some(index)) => available.get(index).cloned().ok_or_else(|| {
                    CliError::usage(format!(
                        "壁纸索引超出范围：{index}（可用 {} 项）",
                        available.len()
                    ))
                })?,
                _ => {
                    return Err(CliError::usage(
                        "wallpaper use 需要壁纸 key 或 --index N（二选一）",
                    ));
                }
            };
            if key.starts_with("custom:") {
                if !ops::custom_wallpaper_keys(&settings)
                    .iter()
                    .any(|candidate| candidate == &key)
                {
                    return Err(CliError::usage(format!(
                        "无效或当前不可用的自定义壁纸：{key}（可使用 wallpaper status 查看 available_keys）"
                    )));
                }
                settings.wallpaper_source = "custom".into();
            } else {
                let official = ops::available_wallpaper_keys(&pack);
                if !official.iter().any(|candidate| candidate == &key) {
                    return Err(CliError::usage(format!(
                        "无效或当前不可用的壁纸 key：{key}（可使用 wallpaper status 查看 available_keys）"
                    )));
                }
                settings.wallpaper_source = "official".into();
            }
            settings.wallpaper = Some(key.clone());
            save_settings(global, &settings)?;
            Ok(json!({
                "source": settings.wallpaper_source,
                "selected_key": key,
            }))
        }
        WallpaperCmd::Source { source } => {
            let mut settings = load_settings(global);
            if source == "custom" && ops::custom_wallpaper_keys(&settings).is_empty() {
                return Err(CliError::runtime(
                    "还没有可用的自定义背景，请先使用 wallpaper set 设置本地图片或目录",
                ));
            }
            settings.wallpaper_source = source;
            let pack = wallpaper::status();
            let keys = ops::available_wallpaper_keys_for(&settings, &pack);
            settings.wallpaper = keys.first().cloned();
            save_settings(global, &settings)?;
            Ok(wallpaper_status_json(&settings))
        }
        WallpaperCmd::Remove { yes } => {
            require_yes(yes, "移除自定义壁纸设置")?;
            let mut settings = load_settings(global);
            ops::clear_custom_wallpaper(&mut settings);
            let pack = wallpaper::status();
            let available = ops::available_wallpaper_keys_for(&settings, &pack);
            settings.wallpaper = available.first().cloned();
            save_settings(global, &settings)?;
            Ok(wallpaper_status_json(&settings))
        }
        WallpaperCmd::Pack(PackCmd::Status) => Ok(pack_json(&wallpaper::status())),
        WallpaperCmd::Pack(PackCmd::Install) => {
            let token = CancelToken::new();
            let result = wallpaper::fetch_pack(
                token.flag().as_ref(),
                |progress| {
                    io.progress(
                        0,
                        Some("wallpaper"),
                        &progress.file,
                        progress.completed_bytes as f64,
                        Some(progress.total_bytes as f64),
                        None,
                        "updated",
                    );
                },
                |level, message| io.log(level, &message),
            )
            .map_err(CliError::runtime)?;
            Ok(pack_json(&result))
        }
        WallpaperCmd::Pack(PackCmd::Remove { yes }) => {
            require_yes(yes, "移除官方壁纸包")?;
            let result = wallpaper::remove_pack().map_err(CliError::runtime)?;
            Ok(pack_json(&result))
        }
    }
}

fn parse_backend_config_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| Value::String(trimmed.to_string()))
}

fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn executable_in_path(name: &str) -> bool {
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|dir| is_executable_file(&dir.join(name)))
}

fn execute_doctor(global: &Global) -> Result<Value, CliError> {
    let mut data = execute_backend_doctor(global)?;
    let settings = load_settings(global);
    let game_dir = data
        .get("game_dir")
        .and_then(Value::as_str)
        .map(PathBuf::from);
    let display = std::env::var_os("WAYLAND_DISPLAY")
        .filter(|value| !value.is_empty())
        .or_else(|| std::env::var_os("DISPLAY").filter(|value| !value.is_empty()))
        .map(|value| value.to_string_lossy().into_owned());
    data["environment"] = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "display": display,
        "session": std::env::var("XDG_SESSION_TYPE").ok(),
    });
    data["tools"] = json!({
        "curl": executable_in_path("curl"),
        "tar": executable_in_path("tar"),
        "sha512sum": executable_in_path("sha512sum"),
        "sha256sum": executable_in_path("sha256sum"),
        "xdg-open": executable_in_path("xdg-open"),
        "python3": executable_in_path("python3"),
        "uv": executable_in_path("uv"),
    });
    data["runtime"] = runtime_json(&runtime::status(&settings, game_dir.as_deref()));
    Ok(data)
}

fn execute_backend_doctor(global: &Global) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let program = managed::resolve_ww_program();
    let is_managed = managed::is_managed(Path::new(&program));
    let spawned = spawn_backend();
    let (stderr_tail, backend_error, game_dir) = match &spawned {
        Ok(client) => {
            let tail = client.stderr_tail();
            let dir = resolve_optional_game_dir(&settings, global, Some(client));
            (tail, Value::Null, dir)
        }
        Err(error) => (
            String::new(),
            json!(error.message),
            resolve_optional_game_dir(&settings, global, None),
        ),
    };
    let settings_path = global.settings_path();
    Ok(json!({
        "program": program,
        "is_managed": is_managed,
        "backend_dir": managed::backend_dir().display().to_string(),
        "managed_ww": managed::managed_ww().display().to_string(),
        "managed_uv": managed::managed_uv().display().to_string(),
        "stderr_tail": stderr_tail,
        "backend_error": backend_error,
        "config_path": settings_path.display().to_string(),
        "config_dir": settings_path.parent().map(|path| path.display().to_string()).unwrap_or_default(),
        "game_dir": game_dir.as_ref().map(|path| path.display().to_string()),
        "wallpaper_dir": wallpaper::pack_dir().display().to_string(),
        "checkpoint_path": checkpoint_path(global).display().to_string(),
        "game_log": runtime::game_log_path().display().to_string(),
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

fn execute_paths(global: &Global, open: bool, target: Option<&str>) -> Result<Value, CliError> {
    let settings = load_settings(global);
    let settings_path = global.settings_path();
    let config_dir = settings_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let client = spawn_backend().ok();
    let game_dir = resolve_optional_game_dir(&settings, global, client.as_ref());
    let mut data = json!({
        "config": config_dir.display().to_string(),
        "settings": settings_path.display().to_string(),
        "wallpaper": wallpaper::pack_dir().display().to_string(),
        "backend": managed::backend_dir().display().to_string(),
        "game": game_dir.as_ref().map(|path| path.display().to_string()),
        "log": runtime::game_log_path().display().to_string(),
        "checkpoint": checkpoint_path(global).display().to_string(),
    });
    if open {
        let target_key = target.unwrap_or("config");
        let Some(value) = data.get(target_key) else {
            return Err(CliError::usage(format!(
                "未知路径目标：{target_key}（可选 config / settings / wallpaper / backend / game / log / checkpoint）"
            )));
        };
        let Some(path) = value.as_str() else {
            return Err(CliError::runtime(format!(
                "路径 {target_key} 尚未设置，无法打开"
            )));
        };
        if target_key == "config" {
            fs::create_dir_all(path)
                .map_err(|error| CliError::runtime(format!("无法创建配置目录 {path}：{error}")))?;
        }
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            return Err(CliError::runtime(format!("无法打开 {path}：{error}")));
        }
        data["opened"] = json!(path);
    }
    Ok(data)
}

fn execute_self_update() -> Result<Value, CliError> {
    let latest = about::fetch_latest_release_tag().map_err(CliError::runtime)?;
    let current = env!("CARGO_PKG_VERSION");
    Ok(json!({
        "current": current,
        "latest": latest,
        "update_available": about::is_newer_version(&latest, current),
        "release_url": about::RELEASES_URL,
    }))
}

fn execute_backend(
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    #[test]
    fn parses_commands_and_global_options() {
        let parsed = parse_args(&args(&["--json", "--game-dir", "/tmp/game", "status"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: true,
                    game_dir: Some("/tmp/game".into()),
                    config: None,
                },
                Command::Status
            )
        );
        let parsed = parse_args(&args(&["game", "launch", "--tier", "UHD", "--json"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: true,
                    game_dir: None,
                    config: None,
                },
                Command::Game(GameCmd::Launch {
                    tier: Some("uhd".into()),
                })
            )
        );
        let parsed = parse_args(&args(&[
            "resource",
            "install",
            "HD",
            "--force-md5",
            "--config-url",
            "https://example.invalid/cfg",
        ]))
        .unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: false,
                    game_dir: None,
                    config: None,
                },
                Command::Resource(ResourceCmd::Install {
                    tier: "hd".into(),
                    force: false,
                    force_md5: Some(true),
                    config_url: Some("https://example.invalid/cfg".into()),
                })
            )
        );
        let parsed = parse_args(&args(&["clean", "delete", "cache", "logs", "--yes"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: false,
                    game_dir: None,
                    config: None,
                },
                Command::Clean(CleanCmd::Delete {
                    keys: vec!["cache".into(), "logs".into()],
                    yes: true,
                })
            )
        );
    }

    #[test]
    fn parses_help_version_and_nested_commands() {
        assert_eq!(parse_args(&args(&["--help"])).unwrap(), Parsed::Help);
        assert_eq!(parse_args(&args(&["help"])).unwrap(), Parsed::Help);
        assert_eq!(parse_args(&args(&["--version"])).unwrap(), Parsed::Version);
        let parsed = parse_args(&args(&["wallpaper", "pack", "remove", "--yes"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: false,
                    game_dir: None,
                    config: None,
                },
                Command::Wallpaper(WallpaperCmd::Pack(PackCmd::Remove { yes: true }))
            )
        );
    }

    #[test]
    fn rejects_bad_arguments() {
        let cases: &[&[&str]] = &[
            &[],
            &["nope"],
            &["status", "extra"],
            &["--game-dir"],
            &["--unknown", "status"],
            &["game"],
            &["game", "launch", "--tier", "4k"],
            &["game", "download", "--server", "tw"],
            &["game", "log", "--tail", "x"],
            &["runtime", "install", "--proton"],
            &["resource", "install"],
            &["resource", "remove", "hd", "--yes", "--force"],
            &["clean", "delete"],
            &["server", "switch", "cn", "--cache-mode"],
            &["config", "set", "foo"],
            &["config", "get"],
            &["wallpaper", "set"],
            &["wallpaper", "set", "x", "--kind", "video"],
            &["wallpaper", "use"],
            &["wallpaper", "use", "--index", "x"],
            &["wallpaper", "use", "night", "--index", "0"],
            &["wallpaper", "source", "other"],
            &["wallpaper", "pack"],
            &["backend", "update", "--no"],
            &["backend", "config"],
            &["backend", "config", "set", "key"],
            &["config", "set", "--json"],
            &["config", "reset", "--keep"],
            &["--config"],
            &["doctor", "extra"],
            &["backend", "ping", "extra"],
            &["paths", "backend"],
            &["self-update", "--bad"],
        ];
        for case in cases {
            let error = parse_args(&args(case)).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Usage, "case: {case:?}");
        }
    }

    #[test]
    fn destructive_commands_require_yes() {
        for case in [
            vec!["game", "stop"],
            vec!["game", "discard-pending"],
            vec!["resource", "remove", "hd"],
            vec!["clean", "delete", "cache"],
            vec!["server", "switch", "cn"],
            vec!["wallpaper", "remove"],
            vec!["wallpaper", "pack", "remove"],
            vec!["backend", "update"],
            vec!["backend", "install"],
            vec!["config", "reset"],
            vec!["game", "update"],
        ] {
            let parsed = parse_args(&args(&case)).unwrap();
            let Parsed::Run(global, command) = parsed else {
                panic!("expected command");
            };
            let mut stdout = Vec::new();
            let mut stderr = Vec::new();
            let io = CliIo::new(global.json, &mut stdout, &mut stderr);
            let error = execute(global, command, &io).unwrap_err();
            assert_eq!(error.kind, ErrorKind::Usage, "case: {case:?}");
            assert!(error.message.contains("--yes"), "case: {case:?}");
        }
    }

    #[test]
    fn renders_json_and_human_output() {
        let success = success_json("status", json!({"server": "cn", "running": false}));
        assert_eq!(success["ok"], json!(true));
        assert_eq!(success["command"], json!("status"));
        assert_eq!(success["data"]["server"], json!("cn"));

        let error = CliError::usage("bad args");
        let payload = error_json("config.get", &error);
        assert_eq!(payload["ok"], json!(false));
        assert_eq!(payload["error"], json!("bad args"));
        assert_eq!(payload["kind"], json!("usage"));

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        {
            let io = CliIo::new(true, &mut stdout, &mut stderr);
            emit_success(
                &io,
                "config.get",
                json!({"key": "wave_motion", "value": true}),
            );
            emit_error(&io, "config.get", &error);
        }
        let output = String::from_utf8(stdout).unwrap();
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: Value = serde_json::from_str(lines[0]).unwrap();
        let second: Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first["ok"], json!(true));
        assert_eq!(second["ok"], json!(false));
        assert!(stderr.is_empty());

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        {
            let io = CliIo::new(false, &mut stdout, &mut stderr);
            emit_success(&io, "test", json!({"flag": true, "items": [1, 2]}));
        }
        let human = String::from_utf8(stdout).unwrap();
        assert!(human.contains("flag: true"));
        assert!(human.contains("- 1"));
    }

    #[test]
    fn writes_progress_to_stderr_only() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        {
            let io = CliIo::new(true, &mut stdout, &mut stderr);
            io.log("info", "hello");
            io.progress(
                1,
                Some("download"),
                "pack",
                1.0,
                Some(2.0),
                Some(3.0),
                "updated",
            );
        }
        assert!(stdout.is_empty());
        let text = String::from_utf8(stderr).unwrap();
        let events: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0]["type"], json!("log"));
        assert_eq!(events[1]["type"], json!("progress"));
        assert_eq!(events[1]["label"], json!("pack"));
    }

    #[test]
    fn config_flow_handles_set_get_invalid_and_unset() {
        let path = std::env::temp_dir().join(format!(
            "ww-launcher-cli-config-test-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);

        let listed = run_config_at(ConfigCmd::List, &path).unwrap();
        assert_eq!(listed["values"]["rotate_secs"], json!(15));

        let set = run_config_at(
            ConfigCmd::Set {
                pairs: vec![("rotate_secs".into(), "999".into())],
                json: None,
            },
            &path,
        )
        .unwrap();
        assert_eq!(set["value"], json!(300));
        let got = run_config_at(
            ConfigCmd::Get {
                key: "rotate_secs".into(),
            },
            &path,
        )
        .unwrap();
        assert_eq!(got["value"], json!(300));

        let invalid = run_config_at(
            ConfigCmd::Set {
                pairs: vec![("rotate_secs".into(), "abc".into())],
                json: None,
            },
            &path,
        )
        .unwrap_err();
        assert_eq!(invalid.kind, ErrorKind::Runtime);
        assert!(invalid.message.contains("rotate_secs"));

        let unknown = run_config_at(
            ConfigCmd::Get {
                key: "missing".into(),
            },
            &path,
        )
        .unwrap_err();
        assert_eq!(unknown.kind, ErrorKind::Runtime);

        let unset = run_config_at(
            ConfigCmd::Unset {
                key: "rotate_secs".into(),
            },
            &path,
        )
        .unwrap();
        assert_eq!(unset["unset"], json!(true));
        assert_eq!(unset["effective_value"], json!(15));

        let dependent = run_config_at(
            ConfigCmd::Set {
                pairs: vec![("custom_wallpaper_path".into(), "/tmp/a.png".into())],
                json: None,
            },
            &path,
        )
        .unwrap_err();
        assert_eq!(dependent.kind, ErrorKind::Runtime);
        assert!(dependent.message.contains("custom_wallpaper_path"));
        let unchanged = run_config_at(
            ConfigCmd::Get {
                key: "custom_wallpaper_path".into(),
            },
            &path,
        )
        .unwrap();
        assert_eq!(unchanged["value"], Value::Null);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn pack_output_uses_count_field_names() {
        let value = pack_json(&wallpaper::WallpaperPackStatus::default());
        assert_eq!(value["installed_count"], json!(0));
        assert_eq!(value["total_count"], json!(0));
        assert!(value.get("installed").is_none());
        assert!(value.get("total").is_none());
    }

    #[test]
    fn usage_error_exits_nonzero_with_json_on_stdout() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with_io(
            args(&["--json", "game", "launch", "--tier", "4k"]),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code, 2);
        let payload: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(payload["ok"], json!(false));
        assert_eq!(payload["kind"], json!("usage"));
        assert!(stderr.is_empty());
    }

    #[test]
    fn runtime_error_exits_nonzero_with_human_message() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with_io(
            args(&["config", "get", "missing_key"]),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert!(stdout.is_empty());
        assert!(String::from_utf8(stderr).unwrap().contains("未知配置项"));
    }

    #[test]
    fn help_and_version_exit_zero() {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with_io(args(&["--help"]), &mut stdout, &mut stderr);
        assert_eq!(code, 0);
        assert!(String::from_utf8(stdout).unwrap().contains("ww-launcher"));

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with_io(args(&["--json", "--help"]), &mut stdout, &mut stderr);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["command"], json!("help"));
        assert!(
            payload["data"]["text"]
                .as_str()
                .is_some_and(|text| text.contains("ww-launcher"))
        );
        assert!(stderr.is_empty());

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = run_with_io(args(&["--json", "--version"]), &mut stdout, &mut stderr);
        assert_eq!(code, 0);
        let payload: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(payload["ok"], json!(true));
        assert_eq!(payload["command"], json!("version"));
    }

    fn temp_path(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ww-launcher-cli-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_global(config: Option<PathBuf>) -> Global {
        Global {
            json: false,
            game_dir: None,
            config: config.map(|path| path.display().to_string()),
        }
    }

    #[test]
    fn parses_new_commands_options_and_config_path() {
        let parsed = parse_args(&args(&["--config", "/tmp/s.json", "status"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                Global {
                    json: false,
                    game_dir: None,
                    config: Some("/tmp/s.json".into()),
                },
                Command::Status
            )
        );
        let parsed = parse_args(&args(&["wallpaper", "use", "custom:/tmp/a.png"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                test_global(None),
                Command::Wallpaper(WallpaperCmd::Use {
                    key: Some("custom:/tmp/a.png".into()),
                    index: None,
                })
            )
        );
        let parsed = parse_args(&args(&["wallpaper", "use", "--index", "2"])).unwrap();
        assert_eq!(
            parsed,
            Parsed::Run(
                test_global(None),
                Command::Wallpaper(WallpaperCmd::Use {
                    key: None,
                    index: Some(2),
                })
            )
        );
        assert_eq!(
            parse_args(&args(&["wallpaper", "source", "official"])).unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Wallpaper(WallpaperCmd::Source {
                    source: "official".into(),
                })
            )
        );
        for (case, expected) in [
            (vec!["game", "gacha"], Command::Game(GameCmd::Gacha)),
            (vec!["game", "pending"], Command::Game(GameCmd::Pending)),
            (vec!["game", "resume"], Command::Game(GameCmd::Resume)),
            (
                vec!["game", "discard-pending", "--yes"],
                Command::Game(GameCmd::DiscardPending { yes: true }),
            ),
        ] {
            assert_eq!(
                parse_args(&args(&case)).unwrap(),
                Parsed::Run(test_global(None), expected)
            );
        }
        assert_eq!(
            parse_args(&args(&[
                "config",
                "set",
                "wave_motion=false",
                "rotate_secs=30",
            ]))
            .unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Config(ConfigCmd::Set {
                    pairs: vec![
                        ("wave_motion".into(), "false".into()),
                        ("rotate_secs".into(), "30".into()),
                    ],
                    json: None,
                })
            )
        );
        assert_eq!(
            parse_args(&args(&[
                "--json",
                "config",
                "set",
                "--json",
                "{\"wave_motion\":false}",
            ]))
            .unwrap(),
            Parsed::Run(
                Global {
                    json: true,
                    game_dir: None,
                    config: None,
                },
                Command::Config(ConfigCmd::Set {
                    pairs: Vec::new(),
                    json: Some("{\"wave_motion\":false}".into()),
                })
            )
        );
        assert_eq!(
            parse_args(&args(&[
                "config",
                "reset",
                "--yes",
                "--keep",
                "game_dir,ui_font",
            ]))
            .unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Config(ConfigCmd::Reset {
                    yes: true,
                    keep: vec!["game_dir".into(), "ui_font".into()],
                })
            )
        );
        assert_eq!(
            parse_args(&args(&["config", "fonts"])).unwrap(),
            Parsed::Run(test_global(None), Command::Config(ConfigCmd::Fonts))
        );
        assert_eq!(
            parse_args(&args(&["backend", "config", "set", "language", "zh-CN"])).unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Backend(BackendCmd::Config(BackendConfigCmd::Set {
                    key: "language".into(),
                    value: "zh-CN".into(),
                }))
            )
        );
        assert_eq!(
            parse_args(&args(&["backend", "install", "--yes"])).unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Backend(BackendCmd::Install { yes: true })
            )
        );
        assert_eq!(
            parse_args(&args(&["backend", "ping"])).unwrap(),
            Parsed::Run(test_global(None), Command::Backend(BackendCmd::Ping))
        );
        assert_eq!(
            parse_args(&args(&["doctor"])).unwrap(),
            Parsed::Run(test_global(None), Command::Doctor)
        );
        assert_eq!(
            parse_args(&args(&["backend", "doctor"])).unwrap(),
            Parsed::Run(test_global(None), Command::Backend(BackendCmd::Doctor))
        );
        assert_eq!(
            parse_args(&args(&["paths", "--open", "backend"])).unwrap(),
            Parsed::Run(
                test_global(None),
                Command::Paths {
                    open: true,
                    target: Some("backend".into()),
                }
            )
        );
        assert_eq!(
            parse_args(&args(&["self-update", "--check"])).unwrap(),
            Parsed::Run(test_global(None), Command::SelfUpdate { check: true })
        );
    }

    #[test]
    fn batch_config_validates_resets_and_lists_fonts() {
        let dir = temp_path("batch-config");
        let path = dir.join("settings.json");

        let batch = run_config_at(
            ConfigCmd::Set {
                pairs: vec![
                    ("wave_motion".into(), "false".into()),
                    ("rotate_secs".into(), "45".into()),
                    ("game_dir".into(), "/tmp/game".into()),
                ],
                json: None,
            },
            &path,
        )
        .unwrap();
        assert_eq!(batch["updated"]["wave_motion"], json!(false));
        assert_eq!(batch["updated"]["game_dir"], json!("/tmp/game"));

        let json_batch = run_config_at(
            ConfigCmd::Set {
                pairs: Vec::new(),
                json: Some("{\"wave_motion\":true,\"rotate_secs\":20}".into()),
            },
            &path,
        )
        .unwrap();
        assert_eq!(json_batch["updated"]["rotate_secs"], json!(20));

        for (key, value) in [
            ("env_vars", "NO_EQUALS"),
            ("resolution", "1920"),
            ("wallpaper", "bogus"),
        ] {
            let error = run_config_at(
                ConfigCmd::Set {
                    pairs: vec![(key.into(), value.into())],
                    json: None,
                },
                &path,
            )
            .unwrap_err();
            assert_eq!(error.kind, ErrorKind::Runtime, "key: {key}");
            assert!(error.message.contains(key), "key: {key}");
        }

        let reset_without_yes = run_config_at(
            ConfigCmd::Reset {
                yes: false,
                keep: vec!["game_dir".into()],
            },
            &path,
        )
        .unwrap_err();
        assert_eq!(reset_without_yes.kind, ErrorKind::Usage);

        let reset = run_config_at(
            ConfigCmd::Reset {
                yes: true,
                keep: vec!["game_dir".into()],
            },
            &path,
        )
        .unwrap();
        assert_eq!(reset["values"]["game_dir"], json!("/tmp/game"));
        assert_eq!(reset["values"]["wave_motion"], json!(true));
        assert_eq!(reset["values"]["rotate_secs"], json!(15));

        let fonts = run_config_at(ConfigCmd::Fonts, &path).unwrap();
        let fonts = fonts["fonts"].as_array().unwrap();
        assert!(fonts.iter().any(|font| font == "Noto Sans CJK SC"));
        assert!(fonts.iter().any(|font| font == "JetBrainsMono NF"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wallpaper_custom_pool_use_source_and_status_flow() {
        let dir = temp_path("wallpaper");
        let config_path = dir.join("settings.json");
        let image = dir.join("custom.png");
        fs::write(&image, b"x").unwrap();
        let canonical = fs::canonicalize(&image).unwrap();
        let custom_key = format!("custom:{}", canonical.display());
        let global = test_global(Some(config_path));
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let io = CliIo::new(false, &mut stdout, &mut stderr);

        let set = execute_wallpaper(
            &global,
            WallpaperCmd::Set {
                path: canonical.display().to_string(),
                kind: None,
            },
            &io,
        )
        .unwrap();
        assert_eq!(set["source"], json!("custom"));
        assert_eq!(set["selected_key"], json!(custom_key));
        assert_eq!(set["image_count"], json!(1));

        let status = execute_wallpaper(&global, WallpaperCmd::Status, &io).unwrap();
        assert!(
            status["available_keys"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| key == &json!(custom_key))
        );

        let by_index = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: None,
                index: Some(0),
            },
            &io,
        )
        .unwrap();
        assert_eq!(by_index["selected_key"], json!(custom_key));
        assert_eq!(by_index["source"], json!("custom"));

        let official = execute_wallpaper(
            &global,
            WallpaperCmd::Source {
                source: "official".into(),
            },
            &io,
        )
        .unwrap();
        assert_eq!(official["source"], json!("official"));
        assert_eq!(
            official["custom"]["path"],
            json!(canonical.display().to_string())
        );
        assert!(
            official["available_keys"]
                .as_array()
                .unwrap()
                .iter()
                .any(|key| key == &json!(custom_key))
        );

        let back = execute_wallpaper(
            &global,
            WallpaperCmd::Source {
                source: "custom".into(),
            },
            &io,
        )
        .unwrap();
        assert_eq!(back["source"], json!("custom"));
        assert_eq!(back["selected_key"], json!(custom_key));

        let error = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: Some("custom:/missing.png".into()),
                index: None,
            },
            &io,
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Usage);
        let error = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: None,
                index: Some(99),
            },
            &io,
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Usage);

        let remove = execute_wallpaper(&global, WallpaperCmd::Remove { yes: true }, &io).unwrap();
        assert_eq!(remove["custom"]["path"], Value::Null);
        assert_eq!(remove["source"], json!("official"));
        let expected = ops::available_wallpaper_keys(&wallpaper::status())
            .into_iter()
            .next();
        assert_eq!(remove["selected_key"], json!(expected));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn wallpaper_use_accepts_direct_local_paths() {
        let dir = temp_path("wallpaper-direct");
        let config_path = dir.join("settings.json");
        let image = dir.join("direct.png");
        fs::write(&image, b"x").unwrap();
        let image_dir = dir.join("pool");
        fs::create_dir_all(&image_dir).unwrap();
        for name in ["b.png", "a.png"] {
            fs::write(image_dir.join(name), b"x").unwrap();
        }
        let global = test_global(Some(config_path));
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let io = CliIo::new(false, &mut stdout, &mut stderr);
        let canonical = fs::canonicalize(&image).unwrap();
        let custom_key = format!("custom:{}", canonical.display());

        let used = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: Some(image.display().to_string()),
                index: None,
            },
            &io,
        )
        .unwrap();
        assert_eq!(used["source"], json!("custom"));
        assert_eq!(used["selected_key"], json!(custom_key));
        assert_eq!(used["kind"], json!("file"));
        assert_eq!(used["image_count"], json!(1));

        let prefixed = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: Some(format!("custom:{}", image_dir.display())),
                index: None,
            },
            &io,
        )
        .unwrap();
        assert_eq!(prefixed["source"], json!("custom"));
        assert_eq!(prefixed["kind"], json!("directory"));
        assert_eq!(prefixed["image_count"], json!(2));
        assert_eq!(prefixed["images"], json!(["a.png", "b.png"]));

        for key in ["/missing/wallpaper.png", "custom:/missing/wallpaper.png", "missing-key"] {
            let error = execute_wallpaper(
                &global,
                WallpaperCmd::Use {
                    key: Some(key.into()),
                    index: None,
                },
                &io,
            )
            .unwrap_err();
            assert_eq!(error.kind, ErrorKind::Usage, "key: {key}");
        }
        let error = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: Some("/missing/wallpaper.png".into()),
                index: None,
            },
            &io,
        )
        .unwrap_err();
        assert!(error.message.contains("壁纸 key"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn backend_config_value_and_diagnostic_paths() {
        assert_eq!(parse_backend_config_value("zh-CN"), json!("zh-CN"));
        assert_eq!(parse_backend_config_value("  hello "), json!("hello"));
        assert_eq!(parse_backend_config_value("true"), json!(true));
        assert_eq!(parse_backend_config_value("123"), json!(123));
        assert_eq!(parse_backend_config_value("{\"a\":1}"), json!({"a": 1}));

        let dir = temp_path("paths");
        let config_path = dir.join("settings.json");
        run_config_at(
            ConfigCmd::Set {
                pairs: vec![("game_dir".into(), "/tmp/ww-game".into())],
                json: None,
            },
            &config_path,
        )
        .unwrap();
        let global = test_global(Some(config_path.clone()));
        let paths = execute_paths(&global, false, None).unwrap();
        assert_eq!(paths["config"], json!(dir.display().to_string()));
        assert_eq!(paths["settings"], json!(config_path.display().to_string()));
        assert_eq!(paths["game"], json!("/tmp/ww-game"));
        assert!(
            paths["wallpaper"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
        );
        assert!(
            paths["backend"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
        );
        assert!(paths["log"].as_str().is_some_and(|value| !value.is_empty()));

        let error = execute_paths(&global, true, Some("missing")).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Usage);

        let doctor = execute_backend_doctor(&global).unwrap();
        assert!(
            doctor["program"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
        );
        assert!(doctor["is_managed"].is_boolean());
        assert_eq!(
            doctor["config_path"],
            json!(config_path.display().to_string())
        );
        assert_eq!(doctor["game_dir"], json!("/tmp/ww-game"));
        assert!(
            doctor["wallpaper_dir"]
                .as_str()
                .is_some_and(|value| !value.is_empty())
        );
        assert!(doctor.get("stderr_tail").is_some());

        let full = execute_doctor(&global).unwrap();
        assert_eq!(full["config_path"], json!(config_path.display().to_string()));
        assert_eq!(
            full["environment"]["version"],
            json!(env!("CARGO_PKG_VERSION"))
        );
        assert!(full["environment"]["os"].is_string());
        assert!(full["environment"]["arch"].is_string());
        assert!(full["tools"]["curl"].is_boolean());
        assert!(full["tools"]["python3"].is_boolean());
        assert!(full["runtime"]["prefix_dir"].is_string());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_json_serializes_checkpoint_or_null() {
        assert_eq!(pending_json(None), Value::Null);
        let checkpoint = transfer::DownloadCheckpoint {
            schema: 1,
            action: "sync".into(),
            label: "校验".into(),
            ..transfer::DownloadCheckpoint::default()
        };
        let value = pending_json(Some(checkpoint.clone()));
        assert_eq!(value["action"], json!("sync"));
        assert_eq!(value["label"], json!("校验"));

        let dir = temp_path("pending");
        let config = dir.join("settings.json");
        let checkpoint_path = dir.join("download-checkpoint.json");
        transfer::save_pending_at(&checkpoint, &checkpoint_path).unwrap();
        let global = test_global(Some(config));
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let io = CliIo::new(false, &mut stdout, &mut stderr);
        let pending = execute(global.clone(), Command::Game(GameCmd::Pending), &io).unwrap();
        assert_eq!(pending["pending"]["action"], json!("sync"));
        assert_eq!(
            pending["path"],
            json!(checkpoint_path.display().to_string())
        );
        let discarded = execute(
            global,
            Command::Game(GameCmd::DiscardPending { yes: true }),
            &io,
        )
        .unwrap();
        assert_eq!(discarded["discarded"], json!(true));
        assert_eq!(discarded["had_pending"], json!(true));
        assert!(!checkpoint_path.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
