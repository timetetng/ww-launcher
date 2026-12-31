use std::cell::RefCell;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};
use ww_launcher::managed;

use crate::model::{
    self, AppSettings, ConfigSnapshot, RealStatus, ResourceTier, UpdateCheck, game_path_from,
};
use crate::ops;
use crate::runtime::{self, SetupOptions};
use crate::wallpaper;

const HELP: &str = r#"ww-launcher - 鸣潮 · 潮汐驾驶台

用法：
  ww-launcher                              启动图形界面
  ww-launcher [--json] [--game-dir PATH] <命令> [选项]

全局选项：
  --json               stdout 只输出单个结构化 JSON；进度与日志以 JSON Lines 写入 stderr
  --game-dir PATH      覆盖本次命令使用的游戏目录
  -h, --help           显示帮助
  -V, --version        显示启动器版本

状态：
  status               汇总服务器/游戏、运行环境、运行状态、版本与资源档位

游戏：
  game launch [--tier sd|hd|uhd]
  game stop --yes
  game running
  game log [--tail N]
  game download [--server cn|bilibili|global] [--tier sd|hd|uhd] [--force]
  game sync [--new] [--recheck]
  game update [--check] [--yes]        检查并按状态执行游戏更新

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
  config set <key> <value>
  config unset <key>

壁纸：
  wallpaper status
  wallpaper set <图片或目录> [--kind file|directory]
  wallpaper use <night|jade|amber|pack:ID>
  wallpaper remove --yes
  wallpaper pack status
  wallpaper pack install
  wallpaper pack remove --yes

后端（ww-manager）：
  backend version
  backend update --yes

退出码：0 成功，1 运行失败，2 参数或用法错误。
破坏性操作需要显式 --yes；命令不会弹出窗口或等待交互输入。
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Global {
    json: bool,
    game_dir: Option<String>,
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
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Game(GameCmd::Launch { .. }) => "game.launch",
            Self::Game(GameCmd::Stop { .. }) => "game.stop",
            Self::Game(GameCmd::Running) => "game.running",
            Self::Game(GameCmd::Log { .. }) => "game.log",
            Self::Game(GameCmd::Download { .. }) => "game.download",
            Self::Game(GameCmd::Sync { .. }) => "game.sync",
            Self::Game(GameCmd::Update { .. }) => "game.update",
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
            Self::Wallpaper(WallpaperCmd::Status) => "wallpaper.status",
            Self::Wallpaper(WallpaperCmd::Set { .. }) => "wallpaper.set",
            Self::Wallpaper(WallpaperCmd::Use { .. }) => "wallpaper.use",
            Self::Wallpaper(WallpaperCmd::Remove { .. }) => "wallpaper.remove",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Status)) => "wallpaper.pack.status",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Install)) => "wallpaper.pack.install",
            Self::Wallpaper(WallpaperCmd::Pack(PackCmd::Remove { .. })) => "wallpaper.pack.remove",
            Self::Backend(BackendCmd::Version) => "backend.version",
            Self::Backend(BackendCmd::Update { .. }) => "backend.update",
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
    Get { key: String },
    Set { key: String, value: String },
    Unset { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WallpaperCmd {
    Status,
    Set { path: String, kind: Option<String> },
    Use { key: String },
    Remove { yes: bool },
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
    Update { yes: bool },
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
    for arg in args {
        if arg == "--json" {
            json = true;
        } else {
            tokens.push(arg.clone());
        }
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
    Ok(Parsed::Run(Global { json, game_dir }, command))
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
        other => Err(CliError::usage(format!("未知子命令：{other}"))),
    }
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
        "set" => {
            if rest.len() != 2 {
                return Err(CliError::usage("config set 需要 key 和 value"));
            }
            Ok(ConfigCmd::Set {
                key: rest[0].clone(),
                value: rest[1].clone(),
            })
        }
        "unset" => {
            if rest.len() != 1 {
                return Err(CliError::usage("config unset 需要一个 key"));
            }
            Ok(ConfigCmd::Unset {
                key: rest[0].clone(),
            })
        }
        other => Err(CliError::usage(format!("未知 config 子命令：{other}"))),
    }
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
            if rest.len() != 1 {
                return Err(CliError::usage("wallpaper use 需要一个壁纸 key"));
            }
            Ok(WallpaperCmd::Use {
                key: rest[0].clone(),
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

fn run_backend_op<T, F>(client: &BackendClient, io: &CliIo<'_>, task: F) -> Result<T, CliError>
where
    T: Send + 'static,
    F: FnOnce(BackendClient) -> T + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let worker_client = client.clone();
    let handle = thread::spawn(move || {
        let _ = tx.send(task(worker_client));
    });
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(result) => {
                drain_backend_events(client, io);
                let _ = handle.join();
                return Ok(result);
            }
            Err(RecvTimeoutError::Timeout) => drain_backend_events(client, io),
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

fn wallpaper_status_json(settings: &AppSettings) -> Value {
    let pack = wallpaper::status();
    let images = wallpaper::collect_custom_images(
        settings.custom_wallpaper_kind.as_deref(),
        settings.custom_wallpaper_path.as_deref(),
    );
    let available_keys = ops::available_wallpaper_keys(&pack);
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
        Command::Config(command) => run_config_at(command, &model::settings_path()),
        Command::Wallpaper(command) => execute_wallpaper(command, io),
        Command::Backend(command) => execute_backend(&global, command, io),
    }
}

fn execute_status(global: &Global) -> Result<Value, CliError> {
    let settings = AppSettings::load();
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
    }))
}

fn execute_game(global: &Global, command: GameCmd, io: &CliIo<'_>) -> Result<Value, CliError> {
    match command {
        GameCmd::Launch { tier } => {
            let settings = AppSettings::load();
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
            let settings = AppSettings::load();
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
            let settings = AppSettings::load();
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
        GameCmd::Download {
            server,
            tier,
            force,
        } => {
            let settings = AppSettings::load();
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let result = run_backend_op(&client, io, move |client| {
                client.download(&game_dir, &server, &tier, force)
            })?;
            result.map_err(backend_error)
        }
        GameCmd::Sync { new, recheck } => {
            let settings = AppSettings::load();
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let result = run_backend_op(&client, io, move |client| {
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
            let settings = AppSettings::load();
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
            let (action, result) = run_backend_op(&client, io, move |client| {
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
    let settings = AppSettings::load();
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
            let options = SetupOptions {
                proton_override: proton,
                yes,
                no_install,
                check_only: check,
                rebuild,
                cancel: None,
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
    let settings = AppSettings::load();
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
            let result = run_backend_op(&client, io, move |client| {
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
            let result = run_backend_op(&client, io, move |client| {
                client.resource_use(&game_dir, &tier)
            })?;
            result.map_err(backend_error)
        }
        ResourceCmd::Remove { tier, .. } => {
            let result = run_backend_op(&client, io, move |client| {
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
    let settings = AppSettings::load();
    let client = spawn_backend()?;
    let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
    match command {
        CleanCmd::List => client.clean_list(&game_dir).map_err(backend_error),
        CleanCmd::Delete { keys, .. } => {
            let list = client.clean_list(&game_dir).map_err(backend_error)?;
            let categories = model::parse_clean_categories(&list).map_err(CliError::runtime)?;
            let targets =
                ops::resolve_clean_targets(&categories, &keys).map_err(CliError::runtime)?;
            let result = run_backend_op(&client, io, move |client| {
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
            let settings = AppSettings::load();
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let server_name = server.clone();
            let result = run_backend_op(&client, io, move |client| {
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
        ConfigCmd::Set { key, value } => {
            let mut settings = AppSettings::load_from(path);
            let normalized =
                model::config_set_value(&mut settings, &key, &value).map_err(CliError::runtime)?;
            settings.save_to(path).map_err(CliError::runtime)?;
            Ok(json!({
                "key": key,
                "value": normalized,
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
    }
}

fn execute_wallpaper(command: WallpaperCmd, io: &CliIo<'_>) -> Result<Value, CliError> {
    match command {
        WallpaperCmd::Status => Ok(wallpaper_status_json(&AppSettings::load())),
        WallpaperCmd::Set { path, kind } => {
            let settings = AppSettings::load();
            let kind = match kind {
                Some(kind) => kind,
                None => {
                    let resolved = wallpaper::resolve_user_path(&path);
                    let canonical = fs::canonicalize(&resolved)
                        .map_err(|_| CliError::runtime("找不到选择的图片或目录。"))?;
                    if canonical.is_dir() {
                        "directory".to_string()
                    } else {
                        "file".to_string()
                    }
                }
            };
            let (next, images) = ops::prepare_custom_wallpaper(&settings, &kind, &path)
                .map_err(CliError::runtime)?;
            next.save().map_err(CliError::runtime)?;
            Ok(json!({
                "source": next.wallpaper_source,
                "kind": next.custom_wallpaper_kind,
                "path": next.custom_wallpaper_path,
                "image_count": images.len(),
                "images": images.iter().map(|image| image.name.clone()).collect::<Vec<_>>(),
            }))
        }
        WallpaperCmd::Use { key } => {
            let pack = wallpaper::status();
            let available = ops::available_wallpaper_keys(&pack);
            if !available.iter().any(|candidate| candidate == &key) {
                return Err(CliError::usage(format!(
                    "无效或当前不可用的壁纸 key：{key}（可使用 wallpaper status 查看 available_keys）"
                )));
            }
            let mut settings = AppSettings::load();
            settings.wallpaper_source = "official".into();
            settings.wallpaper = Some(key.clone());
            settings.save().map_err(CliError::runtime)?;
            Ok(json!({
                "source": settings.wallpaper_source,
                "selected_key": key,
            }))
        }
        WallpaperCmd::Remove { yes } => {
            require_yes(yes, "移除自定义壁纸设置")?;
            let mut settings = AppSettings::load();
            ops::clear_custom_wallpaper(&mut settings);
            settings.save().map_err(CliError::runtime)?;
            Ok(wallpaper_status_json(&settings))
        }
        WallpaperCmd::Pack(PackCmd::Status) => Ok(pack_json(&wallpaper::status())),
        WallpaperCmd::Pack(PackCmd::Install) => {
            let cancel = AtomicBool::new(false);
            let result = wallpaper::fetch_pack(
                &cancel,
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

fn execute_backend(
    global: &Global,
    command: BackendCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        BackendCmd::Version => {
            let settings = AppSettings::load();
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
        BackendCmd::Update { yes } => {
            require_yes(yes, "更新 ww-manager")?;
            let settings = AppSettings::load();
            let program = managed::resolve_ww_program();
            if managed::is_managed(Path::new(&program)) {
                let config = managed::UpdateConfig::from_settings(
                    &settings.update_channel,
                    &settings.update_github_mirror,
                    &settings.update_pypi_mirror,
                );
                let cancel = AtomicBool::new(false);
                let mut log = |level: &'static str, message: String| {
                    io.log(level, &message);
                };
                let version =
                    managed::update(&cancel, &config, &mut log).map_err(CliError::runtime)?;
                return Ok(json!({
                    "success": true,
                    "method": "managed",
                    "version": version,
                }));
            }
            let client = spawn_backend()?;
            let result = run_backend_op(&client, io, |client| client.update())?;
            result.map_err(backend_error)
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
            &["wallpaper", "pack"],
            &["backend", "update", "--no"],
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
            vec!["resource", "remove", "hd"],
            vec!["clean", "delete", "cache"],
            vec!["server", "switch", "cn"],
            vec!["wallpaper", "remove"],
            vec!["wallpaper", "pack", "remove"],
            vec!["backend", "update"],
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
                key: "rotate_secs".into(),
                value: "999".into(),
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
                key: "rotate_secs".into(),
                value: "abc".into(),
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
                key: "custom_wallpaper_path".into(),
                value: "/tmp/a.png".into(),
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
}
