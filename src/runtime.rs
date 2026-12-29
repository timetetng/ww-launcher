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

pub fn expand_home(value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("~/")
        && let Some(home) = env::var_os("HOME")
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(value)
}

pub fn data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        })
}

pub fn linux_home() -> PathBuf {
    env::var_os("WW_LINUX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_home().join("ww-linux"))
}

pub fn game_log_path() -> PathBuf {
    linux_home().join("logs").join("game.log")
}

pub fn prefix_dir(settings: &AppSettings) -> PathBuf {
    if let Some(value) = env::var_os("WW_WINEPREFIX").filter(|value| !value.is_empty()) {
        return PathBuf::from(value);
    }
    if !settings.prefix_path.trim().is_empty() {
        return expand_home(&settings.prefix_path);
    }
    linux_home().join("prefix")
}

pub fn game_exe(game_dir: &Path) -> PathBuf {
    game_dir
        .join("Client")
        .join("Binaries")
        .join("Win64")
        .join("Client-Win64-Shipping.exe")
}

fn emit(log: &mut dyn FnMut(String), line: impl Into<String>) {
    log(line.into());
}

fn is_executable(path: &Path) -> bool {
    path.is_file()
        && path
            .metadata()
            .map(|metadata| metadata.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if is_executable(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn proton_version_file(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("version")).ok()?;
    text.split_whitespace()
        .find(|token| token.starts_with("dwproton-"))
        .map(|token| {
            token
                .trim_start_matches("dwproton-")
                .trim_end_matches("-x86_64")
                .to_string()
        })
}

fn proton_dir_version(dir: &Path) -> Option<String> {
    proton_version_file(dir).or_else(|| {
        let name = dir.file_name()?.to_str()?;
        name.strip_prefix("dwproton-")
            .map(|value| value.trim_end_matches("-x86_64").to_string())
    })
}

fn proton_dir_valid(dir: &Path, version: Option<&str>) -> bool {
    if !is_executable(&dir.join("files").join("bin").join("wine")) {
        return false;
    }
    match version {
        Some(expected) => proton_dir_version(dir).as_deref() == Some(expected),
        None => true,
    }
}

fn proton_candidates() -> Vec<PathBuf> {
    let home = linux_home();
    let mut candidates = Vec::new();
    for key in ["DWPROTON", "WW_PROTON_DIR"] {
        if let Some(value) = env::var_os(key).filter(|value| !value.is_empty()) {
            candidates.push(PathBuf::from(value));
        }
    }
    if let Ok(record) = fs::read_to_string(home.join("dwproton.path")) {
        let value = record.trim();
        if !value.is_empty() {
            candidates.push(PathBuf::from(value));
        }
    }
    if let Ok(entries) = fs::read_dir(&home) {
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.starts_with("dwproton-"))
            })
            .collect();
        dirs.sort();
        candidates.extend(dirs.into_iter().rev());
    }
    for base in [data_home().join("dwproton"), data_home().join("ww-prefix")] {
        if let Ok(entries) = fs::read_dir(base) {
            candidates.extend(
                entries
                    .filter_map(Result::ok)
                    .map(|entry| entry.path())
                    .filter(|path| {
                        path.file_name()
                            .and_then(|name| name.to_str())
                            .is_some_and(|name| name.starts_with("dwproton-"))
                    }),
            );
        }
    }
    candidates
}

fn find_installed_proton(
    custom_dir: Option<&Path>,
    version: Option<&str>,
) -> Option<(PathBuf, String)> {
    if let Some(dir) = custom_dir
        && proton_dir_valid(dir, version)
    {
        return Some((
            dir.to_path_buf(),
            proton_dir_version(dir).unwrap_or_default(),
        ));
    }
    for candidate in proton_candidates() {
        if proton_dir_valid(&candidate, version)
            && let Some(found) = proton_dir_version(&candidate)
        {
            return Some((candidate, found));
        }
    }
    None
}

fn configured_proton(settings: &AppSettings) -> Option<(PathBuf, String)> {
    let requested = settings.proton_version.trim();
    let custom_dir = if settings.proton_dir.trim().is_empty() {
        None
    } else {
        Some(expand_home(&settings.proton_dir))
    };
    let version_filter = if requested.is_empty() || requested.eq_ignore_ascii_case("latest") {
        None
    } else {
        Some(requested)
    };
    find_installed_proton(custom_dir.as_deref(), version_filter)
}

pub fn status(settings: &AppSettings, game_dir: Option<&Path>) -> RuntimeStatus {
    let installed = configured_proton(settings);
    let prefix = prefix_dir(settings);
    RuntimeStatus {
        proton_version: installed.as_ref().map(|(_, version)| version.clone()),
        proton_dir: installed.as_ref().map(|(dir, _)| dir.clone()),
        prefix_ready: prefix_ready(&prefix),
        prefix_dir: prefix,
        game_dir: game_dir.map(Path::to_path_buf),
        game_exists: game_dir.is_some_and(Path::exists),
        game_exe_exists: game_dir.is_some_and(|dir| game_exe(dir).is_file()),
    }
}

pub fn parse_env_vars(raw: &str) -> Result<Vec<(String, String)>, String> {
    let mut values = Vec::new();
    for (index, raw_line) in raw.split(['\n', ';']).enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            return Err(format!("环境变量第 {} 项缺少 '='：{line}", index + 1));
        };
        let key = key.trim();
        if key.is_empty()
            || key.contains(char::is_whitespace)
            || key.contains('\0')
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        {
            return Err(format!("环境变量名无效：{key}"));
        }
        values.push((key.to_string(), value.trim().to_string()));
    }
    Ok(values)
}

pub fn parse_resolution(raw: &str) -> Result<Option<(u32, u32)>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let (width, height) = raw
        .split_once(['x', 'X'])
        .ok_or_else(|| format!("分辨率格式应为 1920x1080：{raw}"))?;
    let width: u32 = width
        .trim()
        .parse()
        .map_err(|_| format!("分辨率宽度无效：{raw}"))?;
    let height: u32 = height
        .trim()
        .parse()
        .map_err(|_| format!("分辨率高度无效：{raw}"))?;
    if width == 0 || height == 0 {
        return Err(format!("分辨率必须大于 0：{raw}"));
    }
    Ok(Some((width, height)))
}

pub fn shell_split(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' | '"' if quote == Some(ch) => quote = None,
            '\'' | '"' if quote.is_none() => quote = Some(ch),
            '\\' if quote != Some('\'') => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            ch if ch.is_whitespace() && quote.is_none() => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

fn curl_output(args: &[&str]) -> Result<String, String> {
    let output = Command::new("curl")
        .args(args)
        .output()
        .map_err(|error| format!("无法执行 curl：{error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn latest_proton_version() -> Result<String, String> {
    let body = curl_output(&[
        "-fsSL",
        "--connect-timeout",
        "20",
        "--max-time",
        "60",
        DWPROTON_RELEASE_API,
    ])?;
    let value: Value = serde_json::from_str(&body)
        .map_err(|error| format!("解析 dwproton 发布信息失败：{error}"))?;
    let tag = value
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "dwproton 发布信息缺少 tag_name".to_string())?;
    let version = tag.trim().trim_start_matches("dwproton-");
    if version.is_empty()
        || !version
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
        || !version.starts_with(|ch: char| ch.is_ascii_digit())
    {
        return Err(format!("无法识别的 dwproton 版本号：{tag}"));
    }
    Ok(version.to_string())
}

fn resolve_proton_version(
    settings: &AppSettings,
    options: &SetupOptions,
    log: Option<&mut dyn FnMut(String)>,
) -> Result<String, String> {
    let requested = options
        .proton_override
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            env::var("WW_DWPROTON_VERSION")
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| settings.proton_version.trim().to_string());
    let requested = requested.trim();
    if !requested.is_empty() && !requested.eq_ignore_ascii_case("latest") {
        let version = requested.trim_start_matches("dwproton-");
        return Ok(version.trim_end_matches("-x86_64").to_string());
    }
    match latest_proton_version() {
        Ok(version) => Ok(version),
        Err(error) => {
            let fallback = find_installed_proton(None, None)
                .map(|(_, version)| version)
                .filter(|version| !version.is_empty())
                .unwrap_or_else(|| DWPROTON_FALLBACK_VERSION.to_string());
            if let Some(log) = log {
                emit(
                    &mut *log,
                    format!("无法获取 dwproton 最新版本（{error}），改用 {fallback}"),
                );
            }
            Ok(fallback)
        }
    }
}

fn require_tool(name: &str, no_install: bool) -> Result<(), String> {
    if find_in_path(name).is_some() {
        return Ok(());
    }
    if no_install {
        Err(format!(
            "缺少系统命令 {name}（--no-install 已禁止自动处理）"
        ))
    } else {
        Err(format!(
            "缺少系统命令 {name}，请先用系统包管理器安装后重试（启动器不会自动提权安装）"
        ))
    }
}

fn is_cancelled(cancel: Option<&AtomicBool>) -> bool {
    cancel.is_some_and(|flag| flag.load(Ordering::SeqCst))
}

fn download_file(
    url: &str,
    destination: &Path,
    log: &mut dyn FnMut(String),
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建下载目录 {}：{error}", parent.display()))?;
    }
    let part = destination.with_extension(format!(
        "{}.part",
        destination
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("download")
    ));
    emit(&mut *log, format!("下载 {url}"));
    let mut child = Command::new("curl")
        .args([
            "-fL",
            "--retry",
            "5",
            "--retry-delay",
            "3",
            "--retry-all-errors",
            "--connect-timeout",
            "20",
            "--speed-limit",
            "1024",
            "--speed-time",
            "60",
            "-o",
        ])
        .arg(&part)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法执行 curl：{error}"))?;
    let status = loop {
        if is_cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&part);
            return Err("已取消".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(error) => return Err(format!("等待 curl 失败：{error}")),
        }
    };
    if !status.success() {
        let _ = fs::remove_file(&part);
        return Err(format!("下载失败：{url}"));
    }
    fs::rename(&part, destination)
        .map_err(|error| format!("无法写入 {}：{error}", destination.display()))
}

fn sha512_of(path: &Path) -> Result<String, String> {
    let output = Command::new("sha512sum")
        .arg(path)
        .output()
        .map_err(|error| format!("无法执行 sha512sum：{error}"))?;
    if !output.status.success() {
        return Err(format!(
            "sha512sum 计算失败：{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase())
}

fn published_sha512(url: &str) -> Option<String> {
    let filename = url.rsplit('/').next()?;
    let checksum_url = format!("{}/{filename}.sha512sum", url.rsplit_once('/')?.0);
    let body = curl_output(&[
        "-fsSL",
        "--connect-timeout",
        "20",
        "--max-time",
        "60",
        &checksum_url,
    ])
    .ok()?;
    let checksum = body.split_whitespace().next()?.to_ascii_lowercase();
    (checksum.len() == 128 && checksum.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(checksum)
}

fn ensure_proton(
    version: &str,
    custom_dir: Option<&Path>,
    log: &mut dyn FnMut(String),
    cancel: Option<&AtomicBool>,
) -> Result<PathBuf, String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if let Some((dir, _)) = find_installed_proton(custom_dir, Some(version)) {
        emit(
            &mut *log,
            format!("复用已安装的 dwproton {version}：{}", dir.display()),
        );
        write_proton_record(&dir);
        return Ok(dir);
    }
    let home = linux_home();
    let asset = format!("dwproton-{version}-x86_64");
    let target = home.join(&asset);
    if is_executable(&target.join("files").join("bin").join("wine")) {
        write_proton_record(&target);
        return Ok(target);
    }
    let archive = home.join("downloads").join(format!("{asset}.tar.xz"));
    let url = env::var("WW_DWPROTON_URL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| format!("{DWPROTON_DOWNLOAD_BASE}/dwproton-{version}/{asset}.tar.xz"));
    if !archive.is_file() {
        download_file(&url, &archive, log, cancel)?;
    }
    let expected = env::var("WW_DWPROTON_SHA512")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|value| value.trim().to_ascii_lowercase())
        .or_else(|| published_sha512(&url));
    if let Some(expected) = expected {
        let actual = sha512_of(&archive)?;
        if actual != expected {
            let _ = fs::remove_file(&archive);
            return Err("dwproton 校验失败，已删除下载文件".into());
        }
        emit(&mut *log, "dwproton SHA512 校验通过");
    } else {
        emit(&mut *log, "警告：未取到 dwproton 官方 SHA512，跳过校验");
    }
    emit(&mut *log, "解压 dwproton");
    let status = Command::new("tar")
        .arg("-xJf")
        .arg(&archive)
        .arg("-C")
        .arg(&home)
        .stdin(Stdio::null())
        .status()
        .map_err(|error| format!("无法执行 tar：{error}"))?;
    if !status.success() {
        return Err(format!("解压 dwproton 失败：{}", archive.display()));
    }
    if !is_executable(&target.join("files").join("bin").join("wine")) {
        return Err(format!(
            "解压后找不到 {}",
            target.join("files/bin/wine").display()
        ));
    }
    write_proton_record(&target);
    Ok(target)
}

fn write_proton_record(dir: &Path) {
    let home = linux_home();
    if fs::create_dir_all(&home).is_ok() {
        let _ = fs::write(home.join("dwproton.path"), format!("{}\n", dir.display()));
    }
}

fn base_runtime_env(proton: &Path) -> Vec<(String, String)> {
    let lib = proton.join("files/lib");
    let lib86 = lib.join("x86_64-linux-gnu");
    let wine_lib = lib.join("wine");
    let vkd3d_lib = lib.join("vkd3d");
    vec![
        ("WINEARCH".into(), "wow64".into()),
        (
            "LD_LIBRARY_PATH".into(),
            join_paths([lib.clone(), lib86], env::var("LD_LIBRARY_PATH").ok()),
        ),
        (
            "WINEDLLPATH".into(),
            join_paths([vkd3d_lib, wine_lib], env::var("WINEDLLPATH").ok()),
        ),
        ("WINEDEBUG".into(), "fixme-all".into()),
        (
            "GST_PLUGIN_SYSTEM_PATH_1_0".into(),
            lib.join("x86_64-linux-gnu/gstreamer-1.0")
                .display()
                .to_string(),
        ),
    ]
}

fn join_paths<const N: usize>(prefix: [PathBuf; N], current: Option<String>) -> String {
    let mut parts: Vec<String> = prefix
        .into_iter()
        .map(|path| path.display().to_string())
        .collect();
    if let Some(current) = current.filter(|value| !value.is_empty()) {
        parts.push(current);
    }
    parts.join(":")
}

fn wineboot_log_path() -> PathBuf {
    linux_home().join("logs").join("wineboot.log")
}

enum WaitError {
    Timeout,
    Cancelled,
    Failed,
}

fn wait_with_timeout(
    child: &mut Child,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<ExitStatus, WaitError> {
    let started = Instant::now();
    loop {
        if is_cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WaitError::Cancelled);
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(_) => return Err(WaitError::Failed),
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(WaitError::Timeout);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn run_logged(
    program: &Path,
    args: &[String],
    envs: &[(String, String)],
    log_path: &Path,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<bool, String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建日志目录：{error}"))?;
    }
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .map_err(|error| format!("无法写入日志 {}：{error}", log_path.display()))?;
    let stderr = log
        .try_clone()
        .map_err(|error| format!("无法复制日志句柄：{error}"))?;
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(envs.iter().cloned())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(stderr));
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法执行 {}：{error}", program.display()))?;
    match wait_with_timeout(&mut child, timeout, cancel) {
        Ok(status) => Ok(status.success()),
        Err(WaitError::Cancelled) => Err("已取消".to_string()),
        Err(WaitError::Timeout) => Err(format!(
            "{} 超时（{} 秒），日志：{}",
            program.display(),
            timeout.as_secs(),
            log_path.display()
        )),
        Err(WaitError::Failed) => Err(format!("等待 {} 失败", program.display())),
    }
}

fn prefix_ready(prefix: &Path) -> bool {
    prefix.join("system.reg").is_file()
        && prefix
            .join("drive_c/windows/system32/kernel32.dll")
            .is_file()
}

fn copy_overwrite(source: &Path, destination: &Path) -> Result<bool, String> {
    if !source.is_file() {
        return Ok(false);
    }
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建目录 {}：{error}", parent.display()))?;
    }
    let _ = fs::remove_file(destination);
    fs::copy(source, destination).map_err(|error| {
        format!(
            "无法复制 {} 到 {}：{error}",
            source.display(),
            destination.display()
        )
    })?;
    Ok(true)
}

fn link_or_copy(source: &Path, destination: &Path) {
    if !source.is_file() {
        return;
    }
    if let Some(parent) = destination.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::remove_file(destination);
    if symlink(source, destination).is_err() {
        let _ = fs::copy(source, destination);
    }
}

fn install_prefix_libraries(proton: &Path, prefix: &Path, log: &mut dyn FnMut(String)) {
    let windows = prefix.join("drive_c/windows");
    for (arch, dest) in [("x86_64-windows", "system32"), ("i386-windows", "syswow64")] {
        let dest_dir = windows.join(dest);
        for dll in ["dxgi", "d3d11"] {
            let source = proton
                .join("files/lib/wine/dxvk")
                .join(arch)
                .join(format!("{dll}.dll"));
            if let Err(error) = copy_overwrite(&source, &dest_dir.join(format!("{dll}.dll"))) {
                emit(&mut *log, format!("警告：复制 {dll}.dll 失败：{error}"));
            }
        }
        for dll in ["d3d12", "d3d12core"] {
            let source = proton
                .join("files/lib/wine/vkd3d-proton")
                .join(arch)
                .join(format!("{dll}.dll"));
            let _ = copy_overwrite(&source, &dest_dir.join(format!("{dll}.dll")));
        }
        let nvapi = proton.join("files/lib/wine/nvapi").join(arch);
        if let Ok(entries) = fs::read_dir(&nvapi) {
            for entry in entries.filter_map(Result::ok) {
                let path = entry.path();
                if path.extension().and_then(|value| value.to_str()) == Some("dll")
                    && let Some(name) = path.file_name()
                {
                    let _ = copy_overwrite(&path, &dest_dir.join(name));
                }
            }
        }
        for dll in ["icuin68", "icuuc68", "icudt68"] {
            let source = proton
                .join("files/lib/wine/icu")
                .join(arch)
                .join(format!("{dll}.dll"));
            let _ = copy_overwrite(&source, &dest_dir.join(format!("{dll}.dll")));
        }
    }
    let mut ngx_found = false;
    for dir in [
        PathBuf::from("/usr/lib/nvidia/wine"),
        PathBuf::from("/usr/lib64/nvidia/wine"),
        PathBuf::from("/usr/lib/x86_64-linux-gnu/nvidia/wine"),
    ] {
        if dir.join("nvngx.dll").is_file() {
            for dll in ["nvngx", "_nvngx"] {
                let _ = copy_overwrite(
                    &dir.join(format!("{dll}.dll")),
                    &windows.join("system32").join(format!("{dll}.dll")),
                );
            }
            emit(&mut *log, format!("NGX 运行时已安装：{}", dir.display()));
            ngx_found = true;
            break;
        }
    }
    if !ngx_found {
        emit(
            &mut *log,
            "提示：未找到驱动自带 nvngx.dll，DLSS 相关选项可能不显示",
        );
    }
    let component = linux_home().join("component").join("riched20.dll");
    if component.is_file() {
        let _ = copy_overwrite(&component, &windows.join("system32").join("riched20.dll"));
        emit(&mut *log, "riched20 补丁组件已应用");
    } else {
        let stock = proton.join("files/lib/wine/x86_64-windows/riched20.dll");
        let _ = copy_overwrite(&stock, &windows.join("system32").join("riched20.dll"));
        emit(
            &mut *log,
            "警告：未提供 riched20 补丁组件，登录协议文本可能乱码",
        );
    }
}

fn install_prefix_fonts(proton: &Path, prefix: &Path, log: &mut dyn FnMut(String)) {
    let source = proton.join("files/share/fonts");
    let Ok(entries) = fs::read_dir(&source) else {
        emit(&mut *log, "提示：dwproton 未携带字体目录，跳过字体链接");
        return;
    };
    let dest = prefix.join("drive_c/windows/Fonts");
    if let Err(error) = fs::create_dir_all(&dest) {
        emit(&mut *log, format!("警告：无法创建字体目录：{error}"));
        return;
    }
    let mut linked = 0usize;
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_file()
            && let Some(name) = path.file_name()
        {
            link_or_copy(&path, &dest.join(name));
            linked += 1;
        }
    }
    emit(&mut *log, format!("字体已链接：{linked} 个"));
}

fn prefix_env(proton: &Path, prefix: &Path) -> Vec<(String, String)> {
    let mut envs = base_runtime_env(proton);
    envs.push(("WINEPREFIX".into(), prefix.display().to_string()));
    envs.push((
        "LANG".into(),
        env::var("LANG").unwrap_or_else(|_| "zh_CN.UTF-8".into()),
    ));
    envs.push((
        "LC_ALL".into(),
        env::var("LC_ALL").unwrap_or_else(|_| "zh_CN.UTF-8".into()),
    ));
    envs
}

fn init_prefix(
    proton: &Path,
    prefix: &Path,
    rebuild: bool,
    log: &mut dyn FnMut(String),
    cancel: Option<&AtomicBool>,
) -> Result<(), String> {
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    if rebuild && prefix.exists() {
        let backup = prefix.with_file_name(format!(
            "{}.backup-{}",
            prefix
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("prefix"),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0)
        ));
        fs::rename(prefix, &backup)
            .map_err(|error| format!("无法备份旧 prefix 到 {}：{error}", backup.display()))?;
        emit(
            &mut *log,
            format!("旧 prefix 已保留到 {}", backup.display()),
        );
    }
    let envs = prefix_env(proton, prefix);
    if prefix_ready(prefix) {
        emit(&mut *log, format!("prefix 已就绪：{}", prefix.display()));
    } else {
        if prefix.exists() {
            let backup = prefix.with_file_name(format!(
                "{}.incomplete-{}",
                prefix
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("prefix"),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|duration| duration.as_secs())
                    .unwrap_or(0)
            ));
            fs::rename(prefix, &backup)
                .map_err(|error| format!("无法移走残缺 prefix 到 {}：{error}", backup.display()))?;
            emit(
                &mut *log,
                format!("残缺 prefix 已移到 {}", backup.display()),
            );
        }
        fs::create_dir_all(prefix)
            .map_err(|error| format!("无法创建 prefix 目录 {}：{error}", prefix.display()))?;
        emit(&mut *log, format!("初始化 prefix：{}", prefix.display()));
        let wine = proton.join("files/bin/wine");
        let log_path = wineboot_log_path();
        let ok = run_logged(
            &wine,
            &["wineboot.exe".to_string(), "-i".to_string()],
            &envs,
            &log_path,
            Duration::from_secs(120),
            cancel,
        )?;
        if !ok {
            return Err(format!("wineboot 失败，详见 {}", log_path.display()));
        }
        let wineserver = proton.join("files/bin/wineserver");
        if is_executable(&wineserver) {
            let _ = run_logged(
                &wineserver,
                &["-w".to_string()],
                &envs,
                &log_path,
                Duration::from_secs(30),
                cancel,
            );
        }
        if !prefix_ready(prefix) {
            return Err(format!(
                "wineboot 后 prefix 仍不完整，日志：{}",
                log_path.display()
            ));
        }
    }
    install_prefix_libraries(proton, prefix, log);
    install_prefix_fonts(proton, prefix, log);
    if linux_home().join("component/riched20.dll").is_file() {
        let _ = run_logged(
            &proton.join("files/bin/wine"),
            &[
                "reg.exe".into(),
                "add".into(),
                r"HKCU\Software\Wine\AppDefaults\Client-Win64-Shipping.exe\DllOverrides".into(),
                "/v".into(),
                "riched20".into(),
                "/t".into(),
                "REG_SZ".into(),
                "/d".into(),
                "n,b".into(),
                "/f".into(),
            ],
            &envs,
            &wineboot_log_path(),
            Duration::from_secs(15),
            cancel,
        );
    }
    emit(&mut *log, format!("prefix 配置完成：{}", prefix.display()));
    Ok(())
}

fn verify_prefix(proton: &Path, prefix: &Path, log: &mut dyn FnMut(String)) -> Result<(), String> {
    let mut missing = Vec::new();
    for (arch, dest) in [("x86_64-windows", "system32"), ("i386-windows", "syswow64")] {
        let dest_dir = prefix.join("drive_c/windows").join(dest);
        let required = [
            ("dxvk", "dxgi.dll"),
            ("dxvk", "d3d11.dll"),
            ("vkd3d-proton", "d3d12.dll"),
            ("vkd3d-proton", "d3d12core.dll"),
            ("icu", "icuin68.dll"),
            ("icu", "icuuc68.dll"),
            ("icu", "icudt68.dll"),
        ];
        for (source_dir, dll) in required {
            let target = dest_dir.join(dll);
            if target.is_file() {
                continue;
            }
            let source = proton
                .join("files/lib/wine")
                .join(source_dir)
                .join(arch)
                .join(dll);
            if !copy_overwrite(&source, &target).unwrap_or(false) {
                missing.push(format!("{dest}/{dll}"));
            }
        }
    }
    if missing.is_empty() {
        emit(&mut *log, "prefix 关键 DLL 自检通过");
        Ok(())
    } else {
        Err(format!("prefix 自检缺少：{}", missing.join(", ")))
    }
}

pub fn setup_linux(
    settings: &AppSettings,
    game_dir: &Path,
    options: &SetupOptions,
    log: &mut dyn FnMut(String),
) -> Result<SetupOutcome, String> {
    if !game_dir.exists() {
        return Err(format!("游戏目录不存在：{}", game_dir.display()));
    }
    if !game_exe(game_dir).is_file() {
        return Err(format!(
            "找不到游戏主程序：{}",
            game_exe(game_dir).display()
        ));
    }
    let prefix = prefix_dir(settings);
    emit(&mut *log, format!("游戏目录：{}", game_dir.display()));
    emit(
        &mut *log,
        format!("运行环境目录：{}", linux_home().display()),
    );
    if options.check_only {
        let Some((proton_dir, proton_version)) = configured_proton(settings) else {
            return Err("未安装 dwproton 运行环境".into());
        };
        if !prefix_ready(&prefix) {
            return Err(format!("prefix 未初始化：{}", prefix.display()));
        }
        emit(
            &mut *log,
            format!("dwproton：{proton_version}（{}）", proton_dir.display()),
        );
        verify_prefix(&proton_dir, &prefix, log)?;
        emit(&mut *log, "运行环境检查通过");
        return Ok(SetupOutcome {
            proton_version: Some(proton_version),
            proton_dir: Some(proton_dir),
            prefix_dir: prefix,
        });
    }
    for tool in ["curl", "tar", "sha512sum"] {
        require_tool(tool, options.no_install)?;
    }
    if !options.yes && !options.no_install {
        emit(&mut *log, "提示：安装过程不会自动调用 sudo 或系统包管理器");
    }
    let cancel = options.cancel.as_deref();
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    let version = resolve_proton_version(settings, options, Some(log))?;
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    emit(&mut *log, format!("解析 dwproton 版本：{version}"));
    let custom_dir = if settings.proton_dir.trim().is_empty() {
        None
    } else {
        Some(expand_home(&settings.proton_dir))
    };
    let proton = ensure_proton(&version, custom_dir.as_deref(), log, cancel)?;
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    let detected = proton_dir_version(&proton).unwrap_or_else(|| version.clone());
    init_prefix(&proton, &prefix, options.rebuild, log, cancel)?;
    if is_cancelled(cancel) {
        return Err("已取消".to_string());
    }
    verify_prefix(&proton, &prefix, log)?;
    emit(&mut *log, "Linux 运行环境安装完成");
    Ok(SetupOutcome {
        proton_version: Some(detected),
        proton_dir: Some(proton),
        prefix_dir: prefix,
    })
}

fn read_tier_from_state(game_dir: &Path) -> Option<String> {
    let candidates = [
        game_dir.join(".ww_manager/state.json"),
        game_dir.join("wwm_resource_state.json"),
    ];
    for path in candidates {
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let tier = value
            .get("active_tier")
            .or_else(|| value.get("default_tier"))
            .or_else(|| value.get("tier"))
            .and_then(Value::as_str)
            .map(|tier| tier.to_ascii_lowercase());
        if let Some(tier) = tier
            && matches!(tier.as_str(), "sd" | "hd" | "uhd")
        {
            return Some(tier);
        }
    }
    None
}

fn launch_env(
    settings: &AppSettings,
    game_dir: &Path,
    tier: Option<&str>,
    log: &mut dyn FnMut(String),
) -> Result<Vec<(String, String)>, String> {
    let home = linux_home();
    let logs = home.join("logs");
    let cache = home.join("cache");
    fs::create_dir_all(&logs).map_err(|error| format!("无法创建日志目录：{error}"))?;
    fs::create_dir_all(&cache).map_err(|error| format!("无法创建缓存目录：{error}"))?;
    let prefix = prefix_dir(settings);
    let mut envs = vec![
        ("WINEPREFIX".into(), prefix.display().to_string()),
        ("WW_GAME_DIR".into(), game_dir.display().to_string()),
        ("WW_LINUX_HOME".into(), home.display().to_string()),
        ("WW_TIER".into(), tier.unwrap_or("hd").to_string()),
        ("WINEARCH".into(), "wow64".into()),
        ("DXVK_ENABLE_NVAPI".into(), "1".into()),
        (
            "WINEDLLOVERRIDES".into(),
            "dxgi,d3d11=n,b;d3d12,d3d12core=n;nvapi,nvapi64=n;dcomp=".into(),
        ),
        (
            "WINE_GST_REGISTRY_DIR".into(),
            home.join("gstreamer-1.0").display().to_string(),
        ),
        ("DXVK_LOG_PATH".into(), logs.display().to_string()),
        ("DXVK_STATE_CACHE_PATH".into(), cache.display().to_string()),
        (
            "VKD3D_SHADER_CACHE_PATH".into(),
            cache.display().to_string(),
        ),
    ];
    if let Some(proton) = status(settings, Some(game_dir)).proton_dir {
        for (key, value) in base_runtime_env(&proton) {
            if key == "WINEDEBUG" {
                continue;
            }
            envs.push((key, value));
        }
    }
    if settings.fps_overlay {
        let mangohud_available = find_in_path("mangohud").is_some()
            || env::var_os("HOME")
                .map(PathBuf::from)
                .is_some_and(|home| home.join(".local/share/mangohud").is_dir());
        if mangohud_available {
            envs.push(("MANGOHUD".into(), "1".into()));
            envs.push((
                "MANGOHUD_CONFIG".into(),
                env::var("MANGOHUD_CONFIG")
                    .ok()
                    .filter(|value| !value.is_empty())
                    .unwrap_or_else(|| DEFAULT_MANGOHUD_CONFIG.into()),
            ));
            if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
                let layer_dir = home.join(".local/share/mangohud/implicit_layer.d");
                if layer_dir.is_dir() {
                    envs.push((
                        "VK_ADD_IMPLICIT_LAYER_PATH".into(),
                        join_paths([layer_dir], env::var("VK_ADD_IMPLICIT_LAYER_PATH").ok()),
                    ));
                }
                let config_file = home.join(".config/MangoHud/MangoHud.conf");
                if config_file.is_file() {
                    envs.push((
                        "MANGOHUD_CONFIGFILE".into(),
                        config_file.display().to_string(),
                    ));
                }
            }
        } else {
            emit(
                &mut *log,
                "提示：未安装 MangoHud，改用 DXVK_HUD=fps 显示帧率",
            );
            envs.push(("DXVK_HUD".into(), "fps".into()));
        }
    }
    for (key, value) in parse_env_vars(&settings.env_vars)? {
        envs.push((key, value));
    }
    Ok(envs)
}

fn build_native_command(
    proton: &Path,
    game_dir: &Path,
    settings: &AppSettings,
    tier: &str,
    log: &mut dyn FnMut(String),
) -> Result<(String, Vec<String>), String> {
    let exe = game_exe(game_dir);
    if !exe.is_file() {
        return Err(format!("找不到游戏主程序：{}", exe.display()));
    }
    let wine = proton.join("files/bin/wine");
    if !is_executable(&wine) {
        return Err(format!("找不到 dwproton wine：{}", wine.display()));
    }
    let mut game_args = vec![format!("-krqlv={tier}")];
    if let Some((width, height)) = parse_resolution(&settings.resolution)? {
        game_args.push(format!("-ResX={width}"));
        game_args.push(format!("-ResY={height}"));
    }
    if settings.fullscreen {
        game_args.push("-fullscreen".into());
    }
    game_args.extend(shell_split(&settings.extra_args));
    let mut command: Vec<String> = vec![
        wine.display().to_string(),
        "./Client-Win64-Shipping.exe".into(),
    ];
    command.extend(game_args);
    if settings.gamescope {
        if let Some(gamescope) = find_in_path("gamescope") {
            let mut wrapped = vec![gamescope.display().to_string()];
            wrapped.extend(shell_split(DEFAULT_GAMESCOPE_ARGS));
            wrapped.push("--".into());
            wrapped.extend(command);
            command = wrapped;
        } else {
            emit(&mut *log, "警告：未安装 gamescope，已忽略 Gamescope 封装");
        }
    }
    if settings.gamemode {
        if let Some(gamemoderun) = find_in_path("gamemoderun") {
            command.insert(0, gamemoderun.display().to_string());
        } else {
            emit(&mut *log, "警告：未安装 gamemode，已忽略 GameMode");
        }
    }
    Ok((command.remove(0), command))
}

fn proc_cmdline(pid: u32) -> Option<String> {
    let raw = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if raw.is_empty() {
        return None;
    }
    Some(
        raw.split(|byte| *byte == 0)
            .map(|part| String::from_utf8_lossy(part))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

fn proc_alive(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    !matches!(rest.trim_start().chars().next(), Some('Z' | 'X') | None)
}

fn proc_pids() -> Vec<u32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .collect()
}

fn normalize_cmdline(value: &str) -> String {
    value.replace('\\', "/").to_ascii_lowercase()
}

fn is_game_main_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("client-win64-shipping.exe")
        || lower_cmdline.contains("wutheringwaves.exe")
}

fn is_game_helper_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("krsdkexternal.exe")
        || lower_cmdline.contains("pcgameplatform.exe")
        || lower_cmdline.contains("game_security_protection.exe")
}

fn proc_has_prefix(pid: u32, prefix: &Path) -> bool {
    let Ok(raw) = fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let target = format!("WINEPREFIX={}", prefix.display());
    raw.split(|byte| *byte == 0)
        .any(|entry| entry == target.as_bytes())
}

fn proc_cwd_in(pid: u32, game_dir: &Path) -> bool {
    let Ok(cwd) = fs::read_link(format!("/proc/{pid}/cwd")) else {
        return false;
    };
    let root = game_dir
        .canonicalize()
        .unwrap_or_else(|_| game_dir.to_path_buf());
    cwd.canonicalize().is_ok_and(|cwd| cwd.starts_with(&root))
}

fn belongs_to_game(
    pid: u32,
    normalized_cmdline: &str,
    game_dir: &Path,
    game_root: &str,
    prefix: &Path,
) -> bool {
    proc_has_prefix(pid, prefix)
        || (!game_root.is_empty() && game_root != "/" && normalized_cmdline.contains(game_root))
        || proc_cwd_in(pid, game_dir)
}

fn collect_game_pids(game_dir: &Path, prefix: &Path) -> Vec<u32> {
    let own = std::process::id();
    let game_root = normalize_cmdline(&game_dir.to_string_lossy());
    let mut pids = Vec::new();
    for pid in proc_pids() {
        if pid == own || !proc_alive(pid) {
            continue;
        }
        let Some(cmdline) = proc_cmdline(pid) else {
            continue;
        };
        let normalized = normalize_cmdline(&cmdline);
        let named = is_game_main_cmdline(&normalized) || is_game_helper_cmdline(&normalized);
        let wine_process = normalized.contains("wine")
            || normalized.contains(".exe")
            || normalized.contains("proton");
        if (named || wine_process)
            && belongs_to_game(pid, &normalized, game_dir, &game_root, prefix)
        {
            pids.push(pid);
        }
    }
    pids
}

pub fn game_running(game_dir: &Path, settings: &AppSettings) -> bool {
    let own = std::process::id();
    let prefix = prefix_dir(settings);
    let game_root = normalize_cmdline(&game_dir.to_string_lossy());
    for pid in proc_pids() {
        if pid == own || !proc_alive(pid) {
            continue;
        }
        let Some(cmdline) = proc_cmdline(pid) else {
            continue;
        };
        let normalized = normalize_cmdline(&cmdline);
        if is_game_main_cmdline(&normalized)
            && belongs_to_game(pid, &normalized, game_dir, &game_root, &prefix)
        {
            return true;
        }
    }
    false
}

fn restart_lock_path(game_dir: &Path) -> PathBuf {
    game_dir.join("Client/Saved/KRLauncherGameRestarting.lock")
}

pub fn take_restart_lock(game_dir: &Path) -> bool {
    let path = restart_lock_path(game_dir);
    if path.is_file() {
        let _ = fs::remove_file(&path);
        true
    } else {
        false
    }
}

fn clear_restart_lock(game_dir: &Path) {
    let _ = fs::remove_file(restart_lock_path(game_dir));
}

pub fn stop_game(game_dir: &Path, settings: &AppSettings) -> Result<usize, String> {
    clear_restart_lock(game_dir);
    let prefix = prefix_dir(settings);
    let initial = collect_game_pids(game_dir, &prefix);
    if initial.is_empty() {
        return Ok(0);
    }
    for pid in &initial {
        unsafe {
            kill(*pid as i32, SIGTERM);
        }
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let remaining = collect_game_pids(game_dir, &prefix);
        if remaining.is_empty() {
            return Ok(initial.len());
        }
        thread::sleep(Duration::from_millis(120));
    }
    let remaining = collect_game_pids(game_dir, &prefix);
    for pid in &remaining {
        unsafe {
            kill(*pid as i32, SIGKILL);
        }
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let remaining = collect_game_pids(game_dir, &prefix);
        if remaining.is_empty() {
            return Ok(initial.len());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let remaining = collect_game_pids(game_dir, &prefix);
    if remaining.is_empty() {
        Ok(initial.len())
    } else {
        Err(format!("部分游戏进程未能关闭：{remaining:?}"))
    }
}

pub fn launch(
    settings: &AppSettings,
    game_dir: &Path,
    tier: Option<&str>,
) -> Result<LaunchInfo, String> {
    if !game_dir.is_dir() {
        return Err(format!("游戏目录不存在：{}", game_dir.display()));
    }
    clear_restart_lock(game_dir);
    let log_path = game_log_path();
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建日志目录：{error}"))?;
    }
    let resolved_tier = tier
        .map(|tier| tier.to_ascii_lowercase())
        .filter(|tier| matches!(tier.as_str(), "sd" | "hd" | "uhd"))
        .or_else(|| read_tier_from_state(game_dir));
    let mut log = |line: String| {
        let _ = line;
    };
    let envs = launch_env(settings, game_dir, resolved_tier.as_deref(), &mut log)?;
    let custom = settings.launch_command.trim();
    let (program, args, mode, working_dir) = if !custom.is_empty() {
        if !custom.contains(char::is_whitespace) && !custom.contains(['\'', '"', ';', '|', '&']) {
            let path = if custom.contains('/') || custom.starts_with('~') {
                expand_home(custom)
            } else {
                find_in_path(custom).ok_or_else(|| format!("自定义启动命令不可执行：{custom}"))?
            };
            if !is_executable(&path) {
                return Err(format!("自定义启动命令不可执行：{}", path.display()));
            }
            (
                path.display().to_string(),
                Vec::new(),
                "custom".to_string(),
                game_dir.to_path_buf(),
            )
        } else {
            (
                "/bin/sh".to_string(),
                vec!["-c".into(), custom.to_string()],
                "custom".to_string(),
                game_dir.to_path_buf(),
            )
        }
    } else {
        let Some((proton, _)) = configured_proton(settings) else {
            return Err("未找到已安装的 dwproton，请先在安装引导中安装 Linux 运行环境".into());
        };
        let prefix = prefix_dir(settings);
        if !prefix_ready(&prefix) {
            return Err(format!(
                "prefix 未初始化：{}，请先在安装引导中安装 Linux 运行环境",
                prefix.display()
            ));
        }
        let Some(tier) = resolved_tier.as_deref() else {
            return Err(
                "无法确认资源档位，请先在安装引导或 ww-manager 中选择已安装的画质档位".into(),
            );
        };
        let (program, args) = build_native_command(&proton, game_dir, settings, tier, &mut log)?;
        let binaries = game_dir.join("Client/Binaries/Win64");
        (program, args, "native".to_string(), binaries)
    };

    let log_file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .map_err(|error| format!("无法写入日志 {}：{error}", log_path.display()))?;
    let stderr = log_file
        .try_clone()
        .map_err(|error| format!("无法复制日志句柄：{error}"))?;
    let mut command = Command::new(&program);
    command
        .args(&args)
        .current_dir(&working_dir)
        .envs(envs.iter().cloned())
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_file))
        .stderr(Stdio::from(stderr));
    unsafe {
        command.pre_exec(|| {
            let result = setsid();
            if result == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("无法启动游戏：{error}"))?;
    let pid = child.id();
    thread::Builder::new()
        .name("ww-game-wait".into())
        .spawn(move || {
            let _ = child.wait();
        })
        .map_err(|error| format!("无法创建等待进程：{error}"))?;
    Ok(LaunchInfo {
        pid,
        mode,
        program,
        game_dir: game_dir.to_path_buf(),
        log_path,
        tier: resolved_tier,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_env_vars_and_rejects_bad_lines() {
        let envs =
            parse_env_vars("FOO=bar; export BAZ = hello=world\n# comment\n\nWINEDLLOVERRIDES=n,b")
                .unwrap();
        assert_eq!(
            envs,
            vec![
                ("FOO".into(), "bar".into()),
                ("BAZ".into(), "hello=world".into()),
                ("WINEDLLOVERRIDES".into(), "n,b".into()),
            ]
        );
        assert!(parse_env_vars("NO_EQUALS").is_err());
        assert!(parse_env_vars("BAD KEY=1").is_err());
    }

    #[test]
    fn parses_resolution_and_shell_args() {
        assert_eq!(parse_resolution("").unwrap(), None);
        assert_eq!(parse_resolution("1920x1080").unwrap(), Some((1920, 1080)));
        assert_eq!(parse_resolution("2560X1440").unwrap(), Some((2560, 1440)));
        assert!(parse_resolution("1920").is_err());
        assert_eq!(
            shell_split("-windowed -ResX=1920 \"-name hello world\" 'a b'"),
            vec!["-windowed", "-ResX=1920", "-name hello world", "a b"]
        );
    }

    #[test]
    fn builds_native_wine_command() {
        let root = env::temp_dir().join(format!("ww-runtime-native-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let game_dir = root.join("game");
        let exe = game_exe(&game_dir);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"fake").unwrap();
        let proton = root.join("proton");
        let wine = proton.join("files/bin/wine");
        fs::create_dir_all(wine.parent().unwrap()).unwrap();
        fs::write(&wine, b"fake").unwrap();
        let mut permissions = fs::metadata(&wine).unwrap().permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&wine, permissions).unwrap();

        let settings = AppSettings {
            gamemode: false,
            gamescope: false,
            fullscreen: true,
            resolution: "1920x1080".into(),
            extra_args: "-windowed -dx12".into(),
            ..AppSettings::default()
        };
        let mut log = |_: String| {};
        let (program, args) =
            build_native_command(&proton, &game_dir, &settings, "HD", &mut log).unwrap();
        assert_eq!(program, wine.display().to_string());
        assert_eq!(args[0], "./Client-Win64-Shipping.exe");
        assert!(args.iter().any(|arg| arg == "-krqlv=HD"));
        assert!(args.iter().any(|arg| arg == "-ResX=1920"));
        assert!(args.iter().any(|arg| arg == "-ResY=1080"));
        assert!(args.iter().any(|arg| arg == "-fullscreen"));
        assert!(args.iter().any(|arg| arg == "-windowed"));
        assert!(args.iter().any(|arg| arg == "-dx12"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn consumes_restart_lock_once() {
        let dir = env::temp_dir().join(format!("ww-runtime-restart-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let lock = restart_lock_path(&dir);
        fs::create_dir_all(lock.parent().unwrap()).unwrap();
        fs::write(&lock, b"").unwrap();
        assert!(lock.is_file());
        assert!(take_restart_lock(&dir));
        assert!(!lock.exists());
        assert!(!take_restart_lock(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_tier_from_state_files() {
        let dir = env::temp_dir().join(format!("ww-runtime-tier-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".ww_manager")).unwrap();
        fs::write(
            dir.join(".ww_manager/state.json"),
            r#"{"active_tier":"UHD"}"#,
        )
        .unwrap();
        assert_eq!(read_tier_from_state(&dir).as_deref(), Some("uhd"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expands_home_and_parses_proton_version() {
        let home = env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        assert_eq!(expand_home("~/Games/WW"), home.join("Games/WW"));
        assert_eq!(expand_home("/tmp/ww"), PathBuf::from("/tmp/ww"));
        let dir = env::temp_dir().join(format!("ww-runtime-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        fs::write(dir.join("version"), "wine dwproton-11.0-17 release").unwrap();
        assert_eq!(proton_dir_version(&dir).as_deref(), Some("11.0-17"));
        let _ = fs::remove_dir_all(&dir);
    }
}
