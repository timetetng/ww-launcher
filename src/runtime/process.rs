use super::*;

use crate::stats;

pub(crate) fn launch_env(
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

pub(crate) fn build_native_command(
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

pub(crate) fn proc_cmdline(pid: u32) -> Option<String> {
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

pub(crate) fn proc_alive(pid: u32) -> bool {
    let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    let Some((_, rest)) = stat.rsplit_once(')') else {
        return false;
    };
    !matches!(rest.trim_start().chars().next(), Some('Z' | 'X') | None)
}

pub(crate) fn proc_pids() -> Vec<u32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .collect()
}

pub(crate) fn normalize_cmdline(value: &str) -> String {
    value.replace('\\', "/").to_ascii_lowercase()
}

pub(crate) fn is_game_main_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("client-win64-shipping.exe")
        || lower_cmdline.contains("wutheringwaves.exe")
}

pub(crate) fn is_game_helper_cmdline(lower_cmdline: &str) -> bool {
    lower_cmdline.contains("krsdkexternal.exe")
        || lower_cmdline.contains("pcgameplatform.exe")
        || lower_cmdline.contains("game_security_protection.exe")
}

pub(crate) fn proc_has_prefix(pid: u32, prefix: &Path) -> bool {
    let Ok(raw) = fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let target = format!("WINEPREFIX={}", prefix.display());
    raw.split(|byte| *byte == 0)
        .any(|entry| entry == target.as_bytes())
}

pub(crate) fn proc_cwd_in(pid: u32, game_dir: &Path) -> bool {
    let Ok(cwd) = fs::read_link(format!("/proc/{pid}/cwd")) else {
        return false;
    };
    let root = game_dir
        .canonicalize()
        .unwrap_or_else(|_| game_dir.to_path_buf());
    cwd.canonicalize().is_ok_and(|cwd| cwd.starts_with(&root))
}

pub(crate) fn belongs_to_game(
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

pub(crate) fn collect_game_pids(game_dir: &Path, prefix: &Path) -> Vec<u32> {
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

pub(crate) fn restart_lock_path(game_dir: &Path) -> PathBuf {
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

pub(crate) fn clear_restart_lock(game_dir: &Path) {
    let _ = fs::remove_file(restart_lock_path(game_dir));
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
        unsafe {
            kill(*pid as i32, SIGTERM);
        }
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
        unsafe {
            kill(*pid as i32, SIGKILL);
        }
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
