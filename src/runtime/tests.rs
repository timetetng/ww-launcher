use super::*;

use std::os::unix::fs::PermissionsExt;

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
