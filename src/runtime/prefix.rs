use super::*;

pub(crate) fn base_runtime_env(proton: &Path) -> Vec<(String, String)> {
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

pub(crate) fn join_paths<const N: usize>(prefix: [PathBuf; N], current: Option<String>) -> String {
    let mut parts: Vec<String> = prefix
        .into_iter()
        .map(|path| path.display().to_string())
        .collect();
    if let Some(current) = current.filter(|value| !value.is_empty()) {
        parts.push(current);
    }
    parts.join(":")
}

pub(crate) fn wineboot_log_path() -> PathBuf {
    linux_home().join("logs").join("wineboot.log")
}

pub(crate) enum WaitError {
    Timeout,
    Cancelled,
    Failed,
}

pub(crate) fn wait_with_timeout(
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

pub(crate) fn run_logged(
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

pub(crate) fn prefix_ready(prefix: &Path) -> bool {
    prefix.join("system.reg").is_file()
        && prefix
            .join("drive_c/windows/system32/kernel32.dll")
            .is_file()
}

pub(crate) fn copy_overwrite(source: &Path, destination: &Path) -> Result<bool, String> {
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

pub(crate) fn link_or_copy(source: &Path, destination: &Path) {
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

pub(crate) fn install_prefix_libraries(proton: &Path, prefix: &Path, log: &mut dyn FnMut(String)) {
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

pub(crate) fn install_prefix_fonts(proton: &Path, prefix: &Path, log: &mut dyn FnMut(String)) {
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

pub(crate) fn prefix_env(proton: &Path, prefix: &Path) -> Vec<(String, String)> {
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

pub(crate) fn init_prefix(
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

pub(crate) fn verify_prefix(
    proton: &Path,
    prefix: &Path,
    log: &mut dyn FnMut(String),
) -> Result<(), String> {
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

pub(crate) fn read_game_version_from_state(game_dir: &Path) -> Option<String> {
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
        let version = value
            .get("game_version")
            .or_else(|| value.get("gameVersion"))
            .or_else(|| value.get("version"))
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty());
        if let Some(version) = version {
            return Some(version.to_string());
        }
    }
    None
}

pub(crate) fn read_tier_from_state(game_dir: &Path) -> Option<String> {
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
