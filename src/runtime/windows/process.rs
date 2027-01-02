use super::*;

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS, GetExitCodeProcess, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW,
    TerminateProcess,
};

use crate::stats;

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn open_process(pid: u32, access: u32) -> Option<OwnedHandle> {
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        None
    } else {
        Some(OwnedHandle(handle))
    }
}

fn process_image_path(pid: u32) -> Option<String> {
    let handle = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buffer = vec![0u16; 32768];
    let mut len = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle.0, 0, buffer.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return None;
    }
    buffer.truncate(len as usize);
    Some(OsString::from_wide(&buffer).to_string_lossy().into_owned())
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|unit| *unit == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn snapshot_processes() -> Vec<(u32, String, Option<String>)> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot.is_null() || snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let guard = OwnedHandle(snapshot);
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut processes = Vec::new();
    let mut ok = unsafe { Process32FirstW(guard.0, &mut entry) };
    while ok != 0 {
        let pid = entry.th32ProcessID;
        let name = wide_to_string(&entry.szExeFile);
        let path = process_image_path(pid);
        processes.push((pid, name, path));
        ok = unsafe { Process32NextW(guard.0, &mut entry) };
    }
    processes
}

fn belongs_to_game(path: Option<&str>, game_root: &str) -> bool {
    if game_root.is_empty() {
        return true;
    }
    let Some(path) = path else {
        return false;
    };
    let normalized = normalize_cmdline(path);
    normalized == game_root || normalized.starts_with(&format!("{game_root}/"))
}

fn normalized_game_root(game_dir: &Path) -> String {
    normalize_cmdline(&game_dir.to_string_lossy())
        .trim_end_matches('/')
        .to_string()
}

fn terminate_process(pid: u32) {
    if let Some(handle) = open_process(pid, PROCESS_TERMINATE) {
        unsafe {
            TerminateProcess(handle.0, 1);
        }
    }
}

pub(crate) fn launch_env(
    settings: &AppSettings,
    game_dir: &Path,
    tier: Option<&str>,
    _log: &mut dyn FnMut(String),
) -> Result<Vec<(String, String)>, String> {
    let mut envs = vec![
        ("WW_GAME_DIR".into(), game_dir.display().to_string()),
        ("WW_TIER".into(), tier.unwrap_or("hd").to_string()),
    ];
    for (key, value) in parse_env_vars(&settings.env_vars)? {
        envs.push((key, value));
    }
    Ok(envs)
}

pub(crate) fn build_native_command(
    game_dir: &Path,
    settings: &AppSettings,
    tier: &str,
    log: &mut dyn FnMut(String),
) -> Result<(String, Vec<String>), String> {
    let exe = game_exe(game_dir);
    if !exe.is_file() {
        return Err(format!("找不到游戏主程序：{}", exe.display()));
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
    if settings.gamescope || settings.gamemode {
        emit(
            &mut *log,
            "提示：Windows 使用原生程序，已忽略 Gamescope 与 GameMode 设置",
        );
    }
    if settings.fps_overlay {
        emit(&mut *log, "提示：Windows 暂不支持 MangoHud 帧率叠加");
    }
    Ok((exe.display().to_string(), game_args))
}

pub fn pid_alive(pid: u32) -> bool {
    let Some(handle) = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
        return false;
    };
    let mut exit_code: u32 = 0;
    let ok = unsafe { GetExitCodeProcess(handle.0, &mut exit_code) };
    ok != 0 && exit_code == STILL_ACTIVE as u32
}

pub(crate) fn collect_game_pids(game_dir: &Path, _prefix: &Path) -> Vec<u32> {
    let own = std::process::id();
    let game_root = normalized_game_root(game_dir);
    let mut pids = Vec::new();
    for (pid, name, path) in snapshot_processes() {
        if pid == 0 || pid == own {
            continue;
        }
        let normalized = normalize_cmdline(&name);
        let named = is_game_main_cmdline(&normalized) || is_game_helper_cmdline(&normalized);
        if named && belongs_to_game(path.as_deref(), &game_root) {
            pids.push(pid);
        }
    }
    pids
}

pub fn game_running(game_dir: &Path, _settings: &AppSettings) -> bool {
    let own = std::process::id();
    let game_root = normalized_game_root(game_dir);
    for (pid, name, path) in snapshot_processes() {
        if pid == 0 || pid == own {
            continue;
        }
        let normalized = normalize_cmdline(&name);
        if is_game_main_cmdline(&normalized) && belongs_to_game(path.as_deref(), &game_root) {
            return true;
        }
    }
    false
}

pub fn stop_game(game_dir: &Path, settings: &AppSettings) -> Result<usize, String> {
    clear_restart_lock(game_dir);
    let prefix = prefix_dir(settings);
    let initial = collect_game_pids(game_dir, &prefix);
    if initial.is_empty() {
        stats::finish_session_clean(stats::unix_now());
        return Ok(0);
    }
    for pid in &initial {
        terminate_process(*pid);
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let remaining = collect_game_pids(game_dir, &prefix);
        if remaining.is_empty() {
            stats::finish_session_clean(stats::unix_now());
            return Ok(initial.len());
        }
        thread::sleep(Duration::from_millis(120));
    }
    let remaining = collect_game_pids(game_dir, &prefix);
    for pid in &remaining {
        terminate_process(*pid);
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        let remaining = collect_game_pids(game_dir, &prefix);
        if remaining.is_empty() {
            stats::finish_session_clean(stats::unix_now());
            return Ok(initial.len());
        }
        thread::sleep(Duration::from_millis(100));
    }
    let remaining = collect_game_pids(game_dir, &prefix);
    if remaining.is_empty() {
        stats::finish_session_clean(stats::unix_now());
        Ok(initial.len())
    } else {
        Err(format!("部分游戏进程未能关闭：{remaining:?}"))
    }
}

#[allow(dead_code)]
pub fn launch(
    settings: &AppSettings,
    game_dir: &Path,
    tier: Option<&str>,
) -> Result<LaunchInfo, String> {
    launch_with_version(settings, game_dir, tier, None)
}

pub fn launch_with_version(
    settings: &AppSettings,
    game_dir: &Path,
    tier: Option<&str>,
    game_version: Option<&str>,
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
            let path = if custom.contains('/') || custom.contains('\\') || custom.starts_with('~') {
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
                "cmd.exe".to_string(),
                vec!["/C".into(), custom.to_string()],
                "custom".to_string(),
                game_dir.to_path_buf(),
            )
        }
    } else {
        let Some(tier) = resolved_tier.as_deref() else {
            return Err(
                "无法确认资源档位，请先在安装引导或 ww-manager 中选择已安装的画质档位".into(),
            );
        };
        let (program, args) = build_native_command(game_dir, settings, tier, &mut log)?;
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
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | DETACHED_PROCESS);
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
    let now = stats::unix_now();
    let version = game_version
        .map(ToString::to_string)
        .or_else(|| read_game_version_from_state(game_dir));
    let prefix = prefix_dir(settings);
    if let Some(session_id) = stats::start_session(
        resolved_tier.as_deref(),
        version.as_deref(),
        game_dir,
        &prefix,
        now,
    ) {
        let monitor_dir = game_dir.to_path_buf();
        let monitor_prefix = prefix;
        let _ = thread::Builder::new()
            .name("ww-game-stats".into())
            .spawn(move || {
                loop {
                    thread::sleep(Duration::from_secs(2));
                    match stats::current_active_id() {
                        Some(active_id) if active_id == session_id => {}
                        _ => break,
                    }
                    let now = stats::unix_now();
                    if collect_game_pids(&monitor_dir, &monitor_prefix).is_empty() {
                        stats::finish_session_if_current(&session_id, now);
                        break;
                    }
                    stats::heartbeat(now);
                }
            });
    }
    Ok(LaunchInfo {
        pid,
        mode,
        program,
        game_dir: game_dir.to_path_buf(),
        log_path,
        tier: resolved_tier,
    })
}
