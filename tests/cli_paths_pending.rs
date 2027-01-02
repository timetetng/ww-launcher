mod common;

use std::fs;

use common::{
    TestEnv, assert_code, assert_runtime_error, assert_success, assert_usage_error, text,
};
use serde_json::{Value, json};

#[test]
fn paths_reports_isolated_locations_and_honors_game_dir_override() {
    let env = TestEnv::new("paths");
    let game_dir = env.game_dir.display().to_string();
    let (value, output) = env.run_json(&["--json", "config", "set", "game_dir", &game_dir]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::String(game_dir.clone()));

    let (value, output) = env.run_json(&["--json", "paths"]);
    assert_code(&output, 0);
    assert_success(&value, "paths");
    let data = &value["data"];
    assert_eq!(
        data["config"],
        Value::String(env.config_dir.display().to_string())
    );
    assert_eq!(
        data["settings"],
        Value::String(env.config.display().to_string())
    );
    assert_eq!(
        data["wallpaper"],
        Value::String(env.config_dir.join("wallpapers").display().to_string())
    );
    assert_eq!(
        data["backend"],
        Value::String(env.backend_dir.display().to_string())
    );
    assert_eq!(data["game"], Value::String(game_dir));
    let expected_log = if cfg!(windows) {
        env.home
            .join(".local")
            .join("share")
            .join("ww-launcher")
            .join("logs")
            .join("game.log")
    } else {
        env.linux_home.join("logs").join("game.log")
    };
    assert_eq!(
        data["log"],
        Value::String(expected_log.display().to_string())
    );
    assert_eq!(
        data["checkpoint"],
        Value::String(env.checkpoint_path().display().to_string())
    );
    assert!(data.get("opened").is_none());

    let other_game = env.root.join("other-game");
    let override_value = format!("--game-dir={}", other_game.display());
    let (value, output) = env.run_json(&["--json", &override_value, "paths"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["game"],
        Value::String(other_game.display().to_string())
    );

    let (value, output) = env.run_json(&["--json", "paths", "--open", "missing"]);
    assert_code(&output, 2);
    assert_usage_error(&value, "paths");
    assert!(value["error"].as_str().unwrap().contains("未知路径目标"));

    let output = env.run(&["paths"]);
    assert_code(&output, 0);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("settings:"), "stdout:\n{stdout}");
    assert!(stdout.contains("checkpoint:"), "stdout:\n{stdout}");
}

#[test]
fn paths_open_reports_unset_target_as_runtime_error_without_opening() {
    let env = TestEnv::new("paths-open-unset");
    let (value, output) = env.run_json(&["--json", "paths", "--open", "game"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "paths");
    assert!(value["error"].as_str().unwrap().contains("尚未设置"));
    assert!(!env.config.exists());
}

#[test]
fn game_pending_reads_checkpoint_and_discard_requires_yes() {
    let env = TestEnv::new("pending");
    let checkpoint = env.checkpoint_path();

    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_success(&value, "game.pending");
    assert_eq!(value["data"]["pending"], Value::Null);
    assert_eq!(
        value["data"]["path"],
        Value::String(checkpoint.display().to_string())
    );
    assert!(!checkpoint.exists());
    assert!(!env.config.exists());

    fs::write(
        &checkpoint,
        json!({"schema": 1, "action": "sync", "label": "校验"}).to_string(),
    )
    .unwrap();
    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["pending"]["action"],
        Value::String("sync".into())
    );
    assert_eq!(
        value["data"]["pending"]["label"],
        Value::String("校验".into())
    );
    assert_eq!(value["data"]["pending"]["schema"], Value::from(1));

    fs::write(
        &checkpoint,
        json!({"schema": 99, "action": "sync", "label": "无效"}).to_string(),
    )
    .unwrap();
    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["pending"], Value::Null);

    fs::write(
        &checkpoint,
        json!({
            "schema": 1,
            "action": "checkout",
            "label": "切服",
            "target": "bilibili",
            "cacheMode": "auto",
            "forceVerify": true
        })
        .to_string(),
    )
    .unwrap();
    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["pending"]["action"],
        Value::String("checkout".into())
    );
    assert_eq!(
        value["data"]["pending"]["target"],
        Value::String("bilibili".into())
    );
    assert_eq!(
        value["data"]["pending"]["cacheMode"],
        Value::String("auto".into())
    );
    assert_eq!(value["data"]["pending"]["forceVerify"], Value::Bool(true));

    let (value, output) = env.run_json(&["--json", "game", "discard-pending"]);
    assert_code(&output, 2);
    assert_usage_error(&value, "game.discard-pending");
    assert!(value["error"].as_str().unwrap().contains("--yes"));
    assert!(checkpoint.exists());

    let (value, output) = env.run_json(&["--json", "game", "discard-pending", "--yes"]);
    assert_code(&output, 0);
    assert_success(&value, "game.discard-pending");
    assert_eq!(value["data"]["discarded"], Value::Bool(true));
    assert_eq!(value["data"]["had_pending"], Value::Bool(true));
    assert_eq!(
        value["data"]["path"],
        Value::String(checkpoint.display().to_string())
    );
    assert!(!checkpoint.exists());

    let (value, output) = env.run_json(&["--json", "game", "discard-pending", "--yes"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["discarded"], Value::Bool(true));
    assert_eq!(value["data"]["had_pending"], Value::Bool(false));
    assert!(!env.config.exists());
}

#[test]
fn config_override_uses_adjacent_checkpoint_and_isolates_env_config() {
    let env = TestEnv::new("pending-config-override");
    let env_checkpoint = env.checkpoint_path();
    let override_dir = env.root.join("override");
    fs::create_dir_all(&override_dir).unwrap();
    let override_config = override_dir.join("settings.json");
    let override_checkpoint = override_dir.join("download-checkpoint.json");

    fs::write(
        &env_checkpoint,
        json!({"schema": 1, "action": "sync", "label": "环境配置"}).to_string(),
    )
    .unwrap();
    fs::write(
        &override_checkpoint,
        json!({"schema": 1, "action": "checkout", "label": "覆盖配置", "target": "cn"}).to_string(),
    )
    .unwrap();

    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["path"],
        Value::String(env_checkpoint.display().to_string())
    );
    assert_eq!(
        value["data"]["pending"]["label"],
        Value::String("环境配置".into())
    );

    let override_str = override_config.to_str().unwrap();
    let (value, output) = env.run_json(&["--json", "--config", override_str, "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["path"],
        Value::String(override_checkpoint.display().to_string())
    );
    assert_eq!(
        value["data"]["pending"]["label"],
        Value::String("覆盖配置".into())
    );

    let (value, output) = env.run_json(&[
        "--json",
        "--config",
        override_str,
        "game",
        "discard-pending",
        "--yes",
    ]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["had_pending"], Value::Bool(true));
    assert!(!override_checkpoint.exists());
    assert!(
        env_checkpoint.exists(),
        "override must not discard the env checkpoint"
    );

    let (value, output) = env.run_json(&["--json", "game", "pending"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["pending"]["label"],
        Value::String("环境配置".into())
    );
}
