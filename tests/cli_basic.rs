mod common;

use common::{
    TestEnv, assert_code, assert_runtime_error, assert_success, assert_usage_error, text,
};
use serde_json::Value;

#[test]
fn version_and_help_work_in_human_and_json_modes() {
    let env = TestEnv::new("version-help");
    let version = env!("CARGO_PKG_VERSION");

    let output = env.run(&["--version"]);
    assert_code(&output, 0);
    assert!(text(&output.stderr).is_empty());
    assert_eq!(
        text(&output.stdout).trim(),
        format!("ww-launcher {version}")
    );

    let output = env.run(&["-V"]);
    assert_code(&output, 0);
    assert_eq!(
        text(&output.stdout).trim(),
        format!("ww-launcher {version}")
    );

    for args in [&["--help"][..], &["-h"][..], &["help"][..]] {
        let output = env.run(args);
        assert_code(&output, 0);
        let stdout = text(&output.stdout);
        assert!(stdout.contains("用法："), "help output:\n{stdout}");
        assert!(stdout.contains("config"), "help output:\n{stdout}");
        assert!(stdout.contains("退出码"), "help output:\n{stdout}");
        assert!(text(&output.stderr).is_empty());
    }

    let (value, output) = env.run_json(&["--json", "--version"]);
    assert_code(&output, 0);
    assert!(text(&output.stderr).is_empty());
    assert_success(&value, "version");
    assert_eq!(value["data"]["version"], Value::String(version.into()));

    let (value, output) = env.run_json(&["--json", "--help"]);
    assert_code(&output, 0);
    assert!(text(&output.stderr).is_empty());
    assert_success(&value, "help");
    assert!(
        value["data"]["text"]
            .as_str()
            .is_some_and(|help| help.contains("ww-launcher"))
    );
}

#[test]
fn json_output_wraps_success_and_errors_on_stdout_with_exit_codes() {
    let env = TestEnv::new("json-shape");

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert!(text(&output.stderr).is_empty());
    assert_success(&value, "config.get");
    assert_eq!(value["data"]["key"], Value::String("rotate_secs".into()));
    assert_eq!(value["data"]["value"], Value::from(15));

    let (value, output) = env.run_json(&["config", "get", "rotate_secs", "--json"]);
    assert_code(&output, 0);
    assert_success(&value, "config.get");

    let (value, output) = env.run_json(&["--json", "no-such-command"]);
    assert_code(&output, 2);
    assert!(text(&output.stderr).is_empty());
    assert_usage_error(&value, "no-such-command");
    assert!(value["error"].as_str().unwrap().contains("未知子命令"));

    let (value, output) = env.run_json(&["--json", "config", "get", "missing_key"]);
    assert_code(&output, 1);
    assert!(text(&output.stderr).is_empty());
    assert_runtime_error(&value, "config.get");
    assert!(value["error"].as_str().unwrap().contains("未知配置项"));

    let output = env.run(&["config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("key: rotate_secs"), "stdout:\n{stdout}");
    assert!(stdout.contains("value: 15"), "stdout:\n{stdout}");

    let output = env.run(&["config", "get", "missing_key"]);
    assert_code(&output, 1);
    assert!(text(&output.stdout).is_empty());
    assert!(text(&output.stderr).contains("错误："));
}

#[test]
fn usage_errors_exit_two_without_creating_config() {
    let env = TestEnv::new("usage-errors");
    let cases: &[(&[&str], &str)] = &[
        (&["--json"], "缺少子命令"),
        (&["--json", "--config"], "--config 缺少路径"),
        (&["--json", "--game-dir"], "--game-dir 缺少路径"),
        (&["--json", "--unknown", "status"], "未知全局选项"),
        (&["--json", "status", "extra"], "多余参数"),
        (&["--json", "game"], "缺少子命令"),
        (
            &["--json", "game", "launch", "--tier", "4k"],
            "无效画质档位",
        ),
        (
            &["--json", "game", "download", "--server", "tw"],
            "无效服务器",
        ),
        (&["--json", "game", "log", "--tail", "x"], "--tail"),
        (&["--json", "resource", "install"], "缺少档位"),
        (
            &["--json", "wallpaper", "set", "x", "--kind", "video"],
            "--kind",
        ),
        (&["--json", "wallpaper", "use"], "壁纸"),
        (&["--json", "wallpaper", "source", "other"], "无效壁纸来源"),
        (&["--json", "config", "set", "foo"], "config set"),
        (&["--json", "config", "set", "--json"], "config set"),
        (&["--json", "paths", "backend"], "多余参数"),
        (&["--json", "self-update", "--bad"], "未知选项"),
        (&["--json", "backend", "config"], "缺少子命令"),
    ];
    for (args, expected_error) in cases {
        let (value, output) = env.run_json(args);
        assert_code(&output, 2);
        assert!(text(&output.stderr).is_empty(), "args: {args:?}");
        assert_usage_error(&value, value["command"].as_str().unwrap());
        let message = value["error"].as_str().unwrap();
        assert!(
            message.contains(expected_error),
            "args: {args:?}, error: {message}"
        );
    }
    assert!(!env.config.exists());
}

#[test]
fn game_update_check_rejects_missing_game_directory() {
    let env = TestEnv::new("game-update-missing-dir");
    let missing = env.root.join("missing-game");
    let missing_str = missing.to_str().unwrap();

    let (value, output) = env.run_json(&[
        "--json",
        "--game-dir",
        missing_str,
        "game",
        "update",
        "--check",
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "game.update");
    assert!(
        value["error"].as_str().unwrap().contains("游戏目录不存在"),
        "payload: {value}"
    );
    assert!(!env.config.exists());

    let (value, output) = env.run_json(&["--json", "config", "set", "game_dir", missing_str]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    let (value, output) = env.run_json(&["--json", "game", "update", "--check"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "game.update");
    assert!(
        value["error"].as_str().unwrap().contains("游戏目录不存在"),
        "payload: {value}"
    );

    let existing = env.game_dir.to_str().unwrap();
    let (value, output) = env.run_json(&[
        "--json",
        "--game-dir",
        existing,
        "game",
        "update",
        "--check",
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "game.update");
    assert!(!value["error"].as_str().unwrap().contains("游戏目录不存在"));
}

#[test]
fn destructive_commands_require_yes_before_touching_files_or_backend() {
    let env = TestEnv::new("yes-guard");
    let cases: &[&[&str]] = &[
        &["game", "stop"],
        &["game", "discard-pending"],
        &["game", "update"],
        &["resource", "remove", "hd"],
        &["clean", "delete", "cache"],
        &["server", "switch", "cn"],
        &["wallpaper", "remove"],
        &["wallpaper", "pack", "remove"],
        &["backend", "update"],
        &["backend", "install"],
        &["config", "reset"],
        &["runtime", "install", "--rebuild"],
    ];
    for case in cases {
        let mut args = vec!["--json"];
        args.extend_from_slice(case);
        let (value, output) = env.run_json(&args);
        assert_code(&output, 2);
        assert_usage_error(&value, value["command"].as_str().unwrap());
        let message = value["error"].as_str().unwrap();
        assert!(
            message.contains("--yes"),
            "case: {case:?}, error: {message}"
        );
    }
    assert!(!env.config.exists());
}
