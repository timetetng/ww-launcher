use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const UV_RELEASE_OFFICIAL: &str = "https://github.com/astral-sh/uv/releases/latest/download/";
const UV_RELEASE_CNB: &str = "https://cnb.cool/astral-sh/uv/-/releases/latest/download/";
const UV_GITHUB_RELEASE_PATH: &str = "https://github.com/astral-sh/uv/releases/latest/download";
const PYPI_OFFICIAL: &str = "https://pypi.org/simple/";
const PYPI_ALIYUN: &str = "https://mirrors.aliyun.com/pypi/simple/";
const PYPI_TENCENT: &str = "https://mirrors.cloud.tencent.com/pypi/simple/";
const PYPI_TUNA: &str = "https://pypi.tuna.tsinghua.edu.cn/simple/";
const PYPI_USTC: &str = "https://pypi.mirrors.ustc.edu.cn/simple/";
const PYTHON_RELEASE_OFFICIAL: &str =
    "https://github.com/astral-sh/python-build-standalone/releases/download";
const PYTHON_MIRROR_NJU: &str =
    "https://mirror.nju.edu.cn/github-release/astral-sh/python-build-standalone/";
const PYTHON_MIRROR_NPMMIRROR: &str =
    "https://registry.npmmirror.com/-/binary/python-build-standalone/";
const UV_VERSION_TIMEOUT: Duration = Duration::from_secs(30);
const DOWNLOAD_CONNECT_TIMEOUT: &str = "8";
const UV_HTTP_TIMEOUT: &str = "15";

/// Launcher-managed ww-manager backend directory under the XDG data dir.
///
/// Layout:
///   uv/uv                  official uv release
///   tools/                 UV_TOOL_DIR
///   bin/ww                 UV_TOOL_BIN_DIR
///   python/                UV_PYTHON_INSTALL_DIR
///   cache/                 UV_CACHE_DIR
///   tmp/                   download and unpack scratch space
pub fn backend_dir() -> PathBuf {
    if let Some(dir) = env::var_os("WW_LAUNCHER_BACKEND_DIR").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    crate::paths::data_dir().join("backend")
}

fn uv_dir() -> PathBuf {
    backend_dir().join("uv")
}

pub fn managed_uv() -> PathBuf {
    uv_dir().join(if cfg!(windows) { "uv.exe" } else { "uv" })
}

fn tools_dir() -> PathBuf {
    backend_dir().join("tools")
}

fn bin_dir() -> PathBuf {
    backend_dir().join("bin")
}

fn python_dir() -> PathBuf {
    backend_dir().join("python")
}

fn cache_dir() -> PathBuf {
    backend_dir().join("cache")
}

fn tmp_dir() -> PathBuf {
    backend_dir().join("tmp")
}

pub fn managed_ww() -> PathBuf {
    bin_dir().join(if cfg!(windows) { "ww.exe" } else { "ww" })
}

pub fn is_managed(path: &Path) -> bool {
    path.starts_with(backend_dir())
}

fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

pub fn find_system_ww() -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let names: &[&str] = if cfg!(windows) {
        &["ww.exe", "ww.cmd", "ww.bat", "ww"]
    } else {
        &["ww"]
    };
    env::split_paths(&path)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|candidate| is_executable(candidate))
}

/// Resolution priority: WW_LAUNCHER_WW > managed ww > system ww on PATH.
pub fn resolve_ww_program() -> String {
    if let Some(program) = env::var("WW_LAUNCHER_WW")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        return program;
    }
    let managed = managed_ww();
    if is_executable(&managed) {
        return managed.to_string_lossy().into_owned();
    }
    if let Some(system) = find_system_ww() {
        return system.to_string_lossy().into_owned();
    }
    "ww".to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChannel {
    Auto,
    Official,
    Mirror,
}

impl UpdateChannel {
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "official" => Self::Official,
            "mirror" => Self::Mirror,
            _ => Self::Auto,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateConfig {
    pub channel: UpdateChannel,
    pub github_mirror: String,
    pub pypi_mirror: String,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            channel: UpdateChannel::Auto,
            github_mirror: String::new(),
            pypi_mirror: String::new(),
        }
    }
}

fn env_override(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn normalize_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return String::new();
    }
    if trimmed.ends_with('/') {
        trimmed.to_string()
    } else {
        format!("{trimmed}/")
    }
}

impl UpdateConfig {
    pub fn from_settings(channel: &str, github_mirror: &str, pypi_mirror: &str) -> Self {
        let mut config = Self {
            channel: UpdateChannel::parse(channel),
            github_mirror: normalize_prefix(github_mirror),
            pypi_mirror: normalize_prefix(pypi_mirror),
        };
        if let Some(value) = env_override("WW_LAUNCHER_UPDATE_CHANNEL") {
            config.channel = UpdateChannel::parse(&value);
        }
        if let Some(value) = env_override("WW_LAUNCHER_GITHUB_MIRROR") {
            config.github_mirror = normalize_prefix(&value);
        }
        if let Some(value) = env_override("WW_LAUNCHER_PYPI_MIRROR") {
            config.pypi_mirror = normalize_prefix(&value);
        }
        config
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct DownloadSource {
    label: String,
    url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PackageSource {
    label: String,
    pypi_index: Option<String>,
    python_mirror: Option<String>,
}

fn uv_download_sources(config: &UpdateConfig, asset: &str) -> Vec<DownloadSource> {
    let mut mirrors = Vec::new();
    if !config.github_mirror.is_empty() {
        mirrors.push(DownloadSource {
            label: "自定义 GitHub 代理".to_string(),
            url: format!("{}{UV_GITHUB_RELEASE_PATH}/{asset}", config.github_mirror),
        });
    }
    mirrors.push(DownloadSource {
        label: "CNB 镜像".to_string(),
        url: format!("{UV_RELEASE_CNB}{asset}"),
    });
    let official = DownloadSource {
        label: "官方 GitHub".to_string(),
        url: format!("{UV_RELEASE_OFFICIAL}{asset}"),
    };
    match config.channel {
        UpdateChannel::Official => vec![official],
        UpdateChannel::Mirror => mirrors,
        UpdateChannel::Auto => {
            let mut sources = vec![official];
            sources.extend(mirrors);
            sources
        }
    }
}

fn package_sources(config: &UpdateConfig) -> Vec<PackageSource> {
    let official = PackageSource {
        label: "官方 PyPI / GitHub".to_string(),
        pypi_index: None,
        python_mirror: None,
    };
    let custom_python = (!config.github_mirror.is_empty())
        .then(|| format!("{}{PYTHON_RELEASE_OFFICIAL}", config.github_mirror));
    let custom_pypi = (!config.pypi_mirror.is_empty()).then(|| config.pypi_mirror.clone());
    let mut mirrors = Vec::new();
    if custom_pypi.is_some() || custom_python.is_some() {
        mirrors.push(PackageSource {
            label: "自定义镜像".to_string(),
            pypi_index: Some(custom_pypi.unwrap_or_else(|| PYPI_ALIYUN.to_string())),
            python_mirror: Some(custom_python.unwrap_or_else(|| PYTHON_MIRROR_NJU.to_string())),
        });
    }
    for (label, pypi, python) in [
        (
            "阿里云 PyPI + 南京大学 Python",
            PYPI_ALIYUN,
            PYTHON_MIRROR_NJU,
        ),
        (
            "腾讯云 PyPI + NPMMirror Python",
            PYPI_TENCENT,
            PYTHON_MIRROR_NPMMIRROR,
        ),
        ("清华 PyPI + 南京大学 Python", PYPI_TUNA, PYTHON_MIRROR_NJU),
        (
            "中科大 PyPI + NPMMirror Python",
            PYPI_USTC,
            PYTHON_MIRROR_NPMMIRROR,
        ),
    ] {
        let source = PackageSource {
            label: label.to_string(),
            pypi_index: Some(pypi.to_string()),
            python_mirror: Some(python.to_string()),
        };
        let duplicate = mirrors.iter().any(|existing| {
            existing.pypi_index == source.pypi_index
                && existing.python_mirror == source.python_mirror
        });
        if !duplicate {
            mirrors.push(source);
        }
    }
    match config.channel {
        UpdateChannel::Official => vec![official],
        UpdateChannel::Mirror => mirrors,
        UpdateChannel::Auto => {
            let mut sources = vec![official];
            sources.extend(mirrors);
            sources
        }
    }
}

fn configure_source_env(cmd: &mut Command, source: &PackageSource) {
    cmd.env_remove("UV_INDEX")
        .env_remove("UV_INDEX_URL")
        .env_remove("UV_PYTHON_INSTALL_MIRROR")
        .env("UV_HTTP_TIMEOUT", UV_HTTP_TIMEOUT)
        .env("UV_HTTP_RETRIES", "0")
        .env(
            "UV_DEFAULT_INDEX",
            source.pypi_index.as_deref().unwrap_or(PYPI_OFFICIAL),
        );
    if let Some(mirror) = &source.python_mirror {
        cmd.env("UV_PYTHON_INSTALL_MIRROR", mirror);
    }
}

fn uv_asset_name(arch: &str) -> Option<&'static str> {
    #[cfg(target_os = "windows")]
    {
        match arch {
            "x86_64" => Some("uv-x86_64-pc-windows-msvc.zip"),
            "aarch64" => Some("uv-aarch64-pc-windows-msvc.zip"),
            _ => None,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        match arch {
            "x86_64" => Some("uv-x86_64-unknown-linux-gnu.tar.gz"),
            "aarch64" => Some("uv-aarch64-unknown-linux-gnu.tar.gz"),
            _ => None,
        }
    }
}

fn cancelled(cancel: &AtomicBool) -> bool {
    cancel.load(Ordering::SeqCst)
}

fn emit(log: &mut dyn FnMut(&'static str, String), level: &'static str, message: String) {
    log(level, message);
}

fn wait_with_cancel(child: &mut Child, cancel: &AtomicBool) -> Result<ExitStatus, String> {
    loop {
        if cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已取消".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {}
            Err(error) => return Err(format!("等待子进程失败：{error}")),
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn uv_works(uv: &Path) -> bool {
    if !is_executable(uv) {
        return false;
    }
    let Ok(mut child) = Command::new(uv)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => {}
            Err(_) => return false,
        }
        if started.elapsed() >= UV_VERSION_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn download_uv_archive(
    cancel: &AtomicBool,
    source: &DownloadSource,
    archive: &Path,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<(), String> {
    let _ = fs::remove_file(archive);
    emit(
        log,
        "info",
        format!("正在下载 uv（{}）：{}", source.label, source.url),
    );
    let curl = if cfg!(windows) { "curl.exe" } else { "curl" };
    let mut child = Command::new(curl)
        .args([
            "-fL",
            "--connect-timeout",
            DOWNLOAD_CONNECT_TIMEOUT,
            "--speed-limit",
            "10240",
            "--speed-time",
            "15",
            "-o",
        ])
        .arg(archive)
        .arg(&source.url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("无法执行 curl：{error}"))?;
    let mut next_report = 0u64;
    let mut last_report = Instant::now();
    loop {
        if cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(archive);
            return Err("已取消".to_string());
        }
        if let Ok(metadata) = fs::metadata(archive) {
            let downloaded = metadata.len();
            if downloaded >= next_report || last_report.elapsed() >= Duration::from_secs(1) {
                emit(log, "info", format!("正在下载 uv：{downloaded} 字节"));
                next_report = downloaded + 4 * 1024 * 1024;
                last_report = Instant::now();
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let _ = fs::remove_file(archive);
                return Err(format!(
                    "{} 下载失败：curl 退出码 {}",
                    source.label,
                    status.code().unwrap_or(-1)
                ));
            }
            Ok(None) => {}
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(archive);
                return Err(format!("{} 等待 curl 失败：{error}", source.label));
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn download_uv(
    cancel: &AtomicBool,
    config: &UpdateConfig,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<(), String> {
    let asset = uv_asset_name(env::consts::ARCH).ok_or_else(|| {
        format!(
            "当前架构 {} 没有可用的官方 uv 发行包，请手动安装 ww-manager。",
            env::consts::ARCH
        )
    })?;
    let scratch = tmp_dir();
    fs::create_dir_all(&scratch)
        .map_err(|error| format!("无法创建临时目录 {}：{error}", scratch.display()))?;
    let archive = scratch.join(asset);
    let sources = uv_download_sources(config, asset);
    let mut errors = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        if cancelled(cancel) {
            return Err("已取消".to_string());
        }
        if index > 0 {
            emit(log, "warning", format!("切换到下载源：{}", source.label));
        }
        match download_uv_archive(cancel, source, &archive, log) {
            Ok(()) => break,
            Err(error) if error == "已取消" => return Err(error),
            Err(error) => {
                emit(log, "warning", format!("{error}，尝试下一个源…"));
                errors.push(error);
            }
        }
        if index + 1 == sources.len() {
            return Err(format!(
                "下载 uv 失败，所有源均不可用：{}",
                errors.join("；")
            ));
        }
    }
    emit(log, "info", "uv 下载完成，正在解压…".to_string());
    let unpack = scratch.join("uv-unpack");
    let _ = fs::remove_dir_all(&unpack);
    fs::create_dir_all(&unpack)
        .map_err(|error| format!("无法创建解压目录 {}：{error}", unpack.display()))?;
    #[cfg(target_os = "windows")]
    {
        let _ = cancel;
        extract_zip_archive(&archive, &unpack)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut unpack_child = Command::new("tar")
            .args(["-xzf"])
            .arg(&archive)
            .arg("-C")
            .arg(&unpack)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("无法执行 tar：{error}"))?;
        let status = wait_with_cancel(&mut unpack_child, cancel)?;
        if !status.success() {
            return Err("解压 uv 发行包失败".to_string());
        }
    }
    let uv_name = if cfg!(windows) { "uv.exe" } else { "uv" };
    let found = find_file_named(&unpack, uv_name, 3)
        .ok_or_else(|| format!("uv 压缩包里没有找到 {uv_name} 可执行文件。"))?;
    fs::create_dir_all(uv_dir())
        .map_err(|error| format!("无法创建 uv 目录 {}：{error}", uv_dir().display()))?;
    let target = managed_uv();
    if target.exists() {
        let _ = fs::remove_file(&target);
    }
    fs::copy(&found, &target).map_err(|error| format!("无法安装 uv：{error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = fs::metadata(&target)
            .map_err(|error| format!("无法读取 uv 权限：{error}"))?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&target, permissions)
            .map_err(|error| format!("无法设置 uv 可执行权限：{error}"))?;
    }
    let _ = fs::remove_file(&archive);
    let _ = fs::remove_dir_all(&unpack);
    if !uv_works(&target) {
        return Err(format!(
            "uv 已下载，但无法运行 {} --version。",
            target.display()
        ));
    }
    emit(log, "success", format!("uv 已就绪：{}", target.display()));
    Ok(())
}

#[cfg(target_os = "windows")]
fn extract_zip_archive(archive: &Path, unpack: &Path) -> Result<(), String> {
    let file = fs::File::open(archive).map_err(|error| format!("无法打开 uv 压缩包：{error}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|error| format!("无法读取 uv 压缩包：{error}"))?;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("无法解压 uv 发行包：{error}"))?;
        let Some(relative) = entry.enclosed_name() else {
            continue;
        };
        let target = unpack.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|error| format!("无法创建解压目录：{error}"))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| format!("无法创建解压目录：{error}"))?;
        }
        let mut output =
            fs::File::create(&target).map_err(|error| format!("无法写入解压文件：{error}"))?;
        std::io::copy(&mut entry, &mut output)
            .map_err(|error| format!("无法解压 uv 发行包：{error}"))?;
    }
    Ok(())
}

fn find_file_named(dir: &Path, name: &str, depth: usize) -> Option<PathBuf> {
    if depth == 0 {
        return None;
    }
    let mut subdirs = Vec::new();
    for entry in fs::read_dir(dir).ok()?.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_file() && path.file_name().and_then(|value| value.to_str()) == Some(name) {
            return Some(path);
        }
        if path.is_dir() {
            subdirs.push(path);
        }
    }
    for subdir in subdirs {
        if let Some(found) = find_file_named(&subdir, name, depth - 1) {
            return Some(found);
        }
    }
    None
}

fn run_uv_command(
    uv: &Path,
    args: &[&str],
    cancel: &AtomicBool,
    source: &PackageSource,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<(), String> {
    let mut cmd = Command::new(uv);
    cmd.args(args)
        .env("UV_TOOL_DIR", tools_dir())
        .env("UV_TOOL_BIN_DIR", bin_dir())
        .env("UV_PYTHON_INSTALL_DIR", python_dir())
        .env("UV_CACHE_DIR", cache_dir())
        .env("UV_PYTHON_DOWNLOADS", "automatic")
        .env("UV_NO_PROGRESS", "1");
    configure_source_env(&mut cmd, source);
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("运行 uv 失败：{error}"))?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (tx, rx) = mpsc::channel::<String>();
    if let Some(stdout) = stdout {
        let tx = tx.clone();
        thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
    }
    if let Some(stderr) = stderr {
        let tx = tx.clone();
        thread::spawn(move || {
            use std::io::{BufRead, BufReader};
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
    }
    drop(tx);
    let mut last_status: Option<String> = None;
    loop {
        while let Ok(line) = rx.try_recv() {
            let trimmed = line.trim().to_string();
            if !trimmed.is_empty() {
                emit(log, "info", trimmed.clone());
                last_status = Some(trimmed);
            }
        }
        if cancelled(cancel) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已取消".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                while let Ok(line) = rx.try_recv() {
                    let trimmed = line.trim().to_string();
                    if !trimmed.is_empty() {
                        emit(log, "info", trimmed.clone());
                        last_status = Some(trimmed);
                    }
                }
                if status.success() {
                    return Ok(());
                }
                return Err(match last_status {
                    Some(detail) => detail,
                    None => format!("退出码 {}", status.code().unwrap_or(-1)),
                });
            }
            Ok(None) => {}
            Err(error) => return Err(format!("等待 uv 失败：{error}")),
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn run_package_with_fallback(
    uv: &Path,
    args: &[&str],
    action: &str,
    cancel: &AtomicBool,
    config: &UpdateConfig,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<(), String> {
    let sources = package_sources(config);
    let mut errors = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        if cancelled(cancel) {
            return Err("已取消".to_string());
        }
        if sources.len() > 1 {
            emit(log, "info", format!("使用{}执行{action}", source.label));
        }
        match run_uv_command(uv, args, cancel, source, log) {
            Ok(()) => return Ok(()),
            Err(error) if error == "已取消" => return Err(error),
            Err(error) => {
                emit(log, "warning", format!("{}失败：{error}", source.label));
                errors.push(format!("{}：{error}", source.label));
                if index + 1 < sources.len() {
                    emit(log, "warning", "切换到下一个镜像源…".to_string());
                }
            }
        }
    }
    Err(format!(
        "{action}失败，所有源均不可用：{}",
        errors.join("；")
    ))
}

fn ensure_uv(
    cancel: &AtomicBool,
    config: &UpdateConfig,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<PathBuf, String> {
    let uv = managed_uv();
    if !uv_works(&uv) {
        download_uv(cancel, config, log)?;
    }
    Ok(uv)
}

fn ww_version(ww: &Path) -> Option<String> {
    let output = Command::new(ww)
        .arg("--version")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Download official uv and install ww-manager with Python 3.13 into backend_dir.
pub fn install(
    cancel: &AtomicBool,
    config: &UpdateConfig,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<String, String> {
    if cancelled(cancel) {
        return Err("已取消".to_string());
    }
    for dir in [
        backend_dir(),
        uv_dir(),
        tools_dir(),
        bin_dir(),
        python_dir(),
        cache_dir(),
        tmp_dir(),
    ] {
        fs::create_dir_all(&dir)
            .map_err(|error| format!("无法创建目录 {}：{error}", dir.display()))?;
    }
    emit(
        log,
        "info",
        "准备安装启动器托管的 ww-manager 后端…".to_string(),
    );
    let uv = ensure_uv(cancel, config, log)?;
    if cancelled(cancel) {
        return Err("已取消".to_string());
    }
    emit(
        log,
        "info",
        "正在安装 ww-manager（uv 会自动下载 Python 3.13）…".to_string(),
    );
    run_package_with_fallback(
        &uv,
        &["tool", "install", "ww-manager", "--python", "3.13"],
        "安装 ww-manager",
        cancel,
        config,
        log,
    )?;
    if cancelled(cancel) {
        return Err("已取消".to_string());
    }
    let ww = managed_ww();
    if !is_executable(&ww) {
        return Err(format!("uv 已完成安装，但没有找到 {}。", ww.display()));
    }
    let version = ww_version(&ww).unwrap_or_else(|| "未知版本".to_string());
    emit(log, "success", format!("ww-manager 已安装：{version}"));
    Ok(version)
}

/// Upgrade the launcher-managed ww-manager installation using uv with mirror fallback.
pub fn update(
    cancel: &AtomicBool,
    config: &UpdateConfig,
    log: &mut dyn FnMut(&'static str, String),
) -> Result<String, String> {
    if cancelled(cancel) {
        return Err("已取消".to_string());
    }
    for dir in [
        backend_dir(),
        uv_dir(),
        tools_dir(),
        bin_dir(),
        python_dir(),
        cache_dir(),
        tmp_dir(),
    ] {
        fs::create_dir_all(&dir)
            .map_err(|error| format!("无法创建目录 {}：{error}", dir.display()))?;
    }
    emit(
        log,
        "info",
        "准备更新启动器托管的 ww-manager 后端…".to_string(),
    );
    let uv = ensure_uv(cancel, config, log)?;
    run_package_with_fallback(
        &uv,
        &["tool", "upgrade", "ww-manager"],
        "更新 ww-manager",
        cancel,
        config,
        log,
    )?;
    let ww = managed_ww();
    if !is_executable(&ww) {
        return Err(format!("更新完成但没有找到 {}。", ww.display()));
    }
    let version = ww_version(&ww).unwrap_or_else(|| "未知版本".to_string());
    emit(log, "success", format!("ww-manager 已更新：{version}"));
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uv_assets_cover_supported_arches() {
        let (x86_64, aarch64) = if cfg!(windows) {
            (
                "uv-x86_64-pc-windows-msvc.zip",
                "uv-aarch64-pc-windows-msvc.zip",
            )
        } else {
            (
                "uv-x86_64-unknown-linux-gnu.tar.gz",
                "uv-aarch64-unknown-linux-gnu.tar.gz",
            )
        };
        assert_eq!(uv_asset_name("x86_64"), Some(x86_64));
        assert_eq!(uv_asset_name("aarch64"), Some(aarch64));
        assert_eq!(uv_asset_name("riscv64"), None);
    }

    #[test]
    fn managed_layout_lives_under_backend_dir() {
        let ww = managed_ww();
        let ww_suffix = if cfg!(windows) {
            "backend/bin/ww.exe"
        } else {
            "backend/bin/ww"
        };
        let uv_suffix = if cfg!(windows) {
            "backend/uv/uv.exe"
        } else {
            "backend/uv/uv"
        };
        assert!(ww.ends_with(ww_suffix));
        assert!(managed_uv().ends_with(uv_suffix));
        assert!(is_managed(&ww));
    }

    #[test]
    fn update_channels_select_expected_sources() {
        let asset = "uv-x86_64-unknown-linux-gnu.tar.gz";
        let official = UpdateConfig {
            channel: UpdateChannel::Official,
            github_mirror: "https://ghfast.top/".into(),
            pypi_mirror: "https://mirror.example/simple/".into(),
        };
        let sources = uv_download_sources(&official, asset);
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].label, "官方 GitHub");
        let packages = package_sources(&official);
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].label, "官方 PyPI / GitHub");

        let mirror = UpdateConfig {
            channel: UpdateChannel::Mirror,
            github_mirror: "https://ghfast.top/".into(),
            pypi_mirror: "https://mirror.example/simple/".into(),
        };
        let sources = uv_download_sources(&mirror, asset);
        assert_eq!(sources[0].label, "自定义 GitHub 代理");
        assert_eq!(
            sources[0].url,
            format!("https://ghfast.top/{UV_GITHUB_RELEASE_PATH}/{asset}")
        );
        let packages = package_sources(&mirror);
        assert_eq!(packages[0].label, "自定义镜像");
        assert_eq!(
            packages[0].pypi_index.as_deref(),
            Some("https://mirror.example/simple/")
        );
        assert!(
            packages
                .iter()
                .all(|source| source.label != "官方 PyPI / GitHub")
        );

        let auto = UpdateConfig::default();
        let sources = uv_download_sources(&auto, asset);
        assert_eq!(sources[0].label, "官方 GitHub");
        assert!(sources.iter().any(|source| source.label == "CNB 镜像"));
        let packages = package_sources(&auto);
        assert_eq!(packages[0].label, "官方 PyPI / GitHub");
        assert!(packages.len() > 1);
    }
}
