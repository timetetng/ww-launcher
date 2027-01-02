use super::*;

pub fn status(settings: &AppSettings, game_dir: Option<&Path>) -> RuntimeStatus {
    let prefix = prefix_dir(settings);
    let exe_exists = game_dir.is_some_and(|dir| game_exe(dir).is_file());
    RuntimeStatus {
        proton_version: None,
        proton_dir: None,
        prefix_ready: exe_exists,
        prefix_dir: prefix,
        game_dir: game_dir.map(Path::to_path_buf),
        game_exists: game_dir.is_some_and(Path::exists),
        game_exe_exists: exe_exists,
    }
}

pub fn setup_runtime(
    settings: &AppSettings,
    game_dir: &Path,
    options: &SetupOptions,
    log: &mut dyn FnMut(String),
) -> Result<SetupOutcome, String> {
    if !game_dir.exists() {
        return Err(format!("游戏目录不存在：{}", game_dir.display()));
    }
    let exe = game_exe(game_dir);
    if !exe.is_file() {
        return Err(format!("找不到游戏主程序：{}", exe.display()));
    }
    emit(&mut *log, format!("游戏目录：{}", game_dir.display()));
    emit(&mut *log, format!("游戏主程序：{}", exe.display()));
    if options
        .cancel
        .as_ref()
        .is_some_and(|cancel| cancel.load(Ordering::SeqCst))
    {
        return Err("已取消".to_string());
    }
    if !options.check_only {
        emit(
            &mut *log,
            "Windows 使用原生游戏程序，无需安装 Proton、prefix 或 DXVK",
        );
    }
    emit(&mut *log, "运行环境检查通过");
    Ok(SetupOutcome {
        proton_version: None,
        proton_dir: None,
        prefix_dir: prefix_dir(settings),
    })
}
