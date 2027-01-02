mod common;

use std::fs;

use common::{
    TestEnv, assert_code, assert_runtime_error, assert_success, assert_usage_error, canonical,
    json_strings, text,
};
use serde_json::Value;

#[test]
fn config_list_get_set_unset_lifecycle() {
    let env = TestEnv::new("config-lifecycle");

    let (value, output) = env.run_json(&["--json", "config", "list"]);
    assert_code(&output, 0);
    assert_success(&value, "config.list");
    assert_eq!(
        value["data"]["path"],
        Value::String(env.config.display().to_string())
    );
    assert_eq!(value["data"]["values"]["rotate_secs"], Value::from(15));
    assert_eq!(value["data"]["values"]["wave_motion"], Value::Bool(true));
    assert_eq!(
        value["data"]["values"]["game_dir"],
        Value::String(String::new())
    );
    assert!(
        !env.config.exists(),
        "config list must not create settings.json"
    );

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_success(&value, "config.get");
    assert_eq!(value["data"]["key"], Value::String("rotate_secs".into()));
    assert_eq!(value["data"]["value"], Value::from(15));
    assert!(
        !env.config.exists(),
        "config get must not create settings.json"
    );

    let (value, output) = env.run_json(&["--json", "config", "set", "rotate_secs", "999"]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["key"], Value::String("rotate_secs".into()));
    assert_eq!(value["data"]["value"], Value::from(300));
    assert_eq!(
        value["data"]["path"],
        Value::String(env.config.display().to_string())
    );
    assert!(env.config.exists());

    let stored: Value = serde_json::from_str(&fs::read_to_string(&env.config).unwrap()).unwrap();
    assert_eq!(stored["rotate_secs"], Value::from(300));

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::from(300));

    let (value, output) = env.run_json(&["--json", "config", "unset", "rotate_secs"]);
    assert_code(&output, 0);
    assert_success(&value, "config.unset");
    assert_eq!(value["data"]["key"], Value::String("rotate_secs".into()));
    assert_eq!(value["data"]["unset"], Value::Bool(true));
    assert_eq!(value["data"]["effective_value"], Value::from(15));

    let stored: Value = serde_json::from_str(&fs::read_to_string(&env.config).unwrap()).unwrap();
    assert!(stored.get("rotate_secs").is_none());

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::from(15));

    let (value, output) = env.run_json(&["--json", "config", "get", "missing_key"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.get");
    assert!(value["error"].as_str().unwrap().contains("未知配置项"));

    let (value, output) = env.run_json(&["--json", "config", "unset", "missing_key"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.unset");

    let (value, output) = env.run_json(&["--json", "config", "unset"]);
    assert_code(&output, 2);
    assert_usage_error(&value, value["command"].as_str().unwrap());
}

#[test]
fn config_batch_json_validation_and_atomicity() {
    let env = TestEnv::new("config-batch");

    let (value, output) = env.run_json(&[
        "--json",
        "config",
        "set",
        "rotate_secs=30",
        "auto_rotate=false",
        "env_vars=FOO=bar; BAR=baz",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["updated"]["rotate_secs"], Value::from(30));
    assert_eq!(value["data"]["updated"]["auto_rotate"], Value::Bool(false));
    assert_eq!(
        value["data"]["updated"]["env_vars"],
        Value::String("FOO=bar; BAR=baz".into())
    );

    let (value, output) = env.run_json(&[
        "--json",
        "config",
        "set",
        "--json",
        r#"{"rotate_secs":25,"wave_motion":false}"#,
    ]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["updated"]["rotate_secs"], Value::from(25));
    assert_eq!(value["data"]["updated"]["wave_motion"], Value::Bool(false));

    let before = fs::read_to_string(&env.config).unwrap();

    let (value, output) = env.run_json(&[
        "--json",
        "config",
        "set",
        "rotate_secs=77",
        "wave_motion=bogus",
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.set");
    assert!(value["error"].as_str().unwrap().contains("wave_motion"));

    let invalid_cases: &[(&str, &str)] = &[
        ("rotate_secs", "abc"),
        ("wave_motion", "maybe"),
        ("unknown_key", "1"),
        ("env_vars", "NO_EQUALS"),
        ("resolution", "1920"),
        ("resolution", "0x1080"),
        ("wallpaper", "bogus"),
        ("custom_wallpaper_path", "/tmp/a.png"),
        ("update_github_mirror", "ftp://bad"),
    ];
    for (key, raw) in invalid_cases {
        let (value, output) = env.run_json(&["--json", "config", "set", key, raw]);
        assert_code(&output, 1);
        assert_runtime_error(&value, "config.set");
        let message = value["error"].as_str().unwrap();
        assert!(message.contains(key), "key: {key}, error: {message}");
        let after = fs::read_to_string(&env.config).unwrap();
        assert_eq!(before, after, "invalid value for {key} modified config");
    }

    for invalid_json in ["{bad", r#"{"unknown":1}"#, r#"{"rotate_secs":"abc"}"#] {
        let (value, output) = env.run_json(&["--json", "config", "set", "--json", invalid_json]);
        assert_code(&output, 1);
        assert_runtime_error(&value, "config.set");
        let after = fs::read_to_string(&env.config).unwrap();
        assert_eq!(before, after, "invalid JSON {invalid_json} modified config");
    }

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::from(25));
    let (value, output) = env.run_json(&["--json", "config", "get", "wave_motion"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::Bool(false));
}

#[test]
fn config_set_wallpaper_respects_current_source_pool() {
    let env = TestEnv::new("config-wallpaper-source");
    let pictures = env.root.join("pictures");
    fs::create_dir_all(&pictures).unwrap();
    let first = pictures.join("one.png");
    let second = pictures.join("two.png");
    fs::write(&first, b"x").unwrap();
    fs::write(&second, b"x").unwrap();
    let outside = env.root.join("outside.png");
    fs::write(&outside, b"x").unwrap();
    let first_key = format!("custom:{}", canonical(&first).display());
    let second_key = format!("custom:{}", canonical(&second).display());
    let outside_key = format!("custom:{}", canonical(&outside).display());

    let args = ["--json", "config", "set", "wallpaper", first_key.as_str()];
    let (value, output) = env.run_json(&args);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.set");
    assert!(value["error"].as_str().unwrap().contains("wallpaper"));
    assert!(!env.config.exists());

    let (value, output) = env.run_json(&["--json", "config", "set", "wallpaper", "night"]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["value"], Value::String("night".into()));
    let before = fs::read_to_string(&env.config).unwrap();

    for invalid in [first_key.clone(), "pack:missing".to_string()] {
        let (value, output) =
            env.run_json(&["--json", "config", "set", "wallpaper", invalid.as_str()]);
        assert_code(&output, 1);
        assert_runtime_error(&value, "config.set");
        assert!(value["error"].as_str().unwrap().contains("wallpaper"));
        assert_eq!(fs::read_to_string(&env.config).unwrap(), before);
    }

    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "set",
        pictures.to_str().unwrap(),
        "--kind",
        "directory",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.set");
    let before = fs::read_to_string(&env.config).unwrap();

    let (value, output) = env.run_json(&["--json", "config", "set", "wallpaper", "night"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.set");
    assert!(value["error"].as_str().unwrap().contains("wallpaper"));
    assert_eq!(fs::read_to_string(&env.config).unwrap(), before);

    let (value, output) =
        env.run_json(&["--json", "config", "set", "wallpaper", second_key.as_str()]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["value"], Value::String(second_key.clone()));
    let stored: Value = serde_json::from_str(&fs::read_to_string(&env.config).unwrap()).unwrap();
    assert_eq!(stored["wallpaper"], Value::String(second_key));

    let before = fs::read_to_string(&env.config).unwrap();
    let (value, output) =
        env.run_json(&["--json", "config", "set", "wallpaper", outside_key.as_str()]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "config.set");
    assert!(value["error"].as_str().unwrap().contains("wallpaper"));
    assert_eq!(fs::read_to_string(&env.config).unwrap(), before);
}

#[test]
fn config_set_json_argument_parses_any_token_and_reports_json_errors() {
    let env = TestEnv::new("config-json-argument");

    for (raw, expected) in [
        ("[1,2]", "JSON 对象"),
        ("not-json", "JSON"),
        ("{bad", "JSON"),
    ] {
        let (value, output) = env.run_json(&["--json", "config", "set", "--json", raw]);
        assert_code(&output, 1);
        assert_runtime_error(&value, "config.set");
        let message = value["error"].as_str().unwrap();
        assert!(message.contains(expected), "raw: {raw}, error: {message}");
        assert!(!env.config.exists(), "raw: {raw} created config");
    }

    let output = env.run(&["config", "set", "--json", "[1,2]"]);
    assert_code(&output, 1);
    assert!(text(&output.stderr).contains("JSON 对象"));
    assert!(!env.config.exists());

    let (value, output) = env.run_json(&["config", "set", "rotate_secs", "30", "--json"]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["value"], Value::from(30));
}

#[test]
fn config_reset_preserves_game_dir_and_supports_keep() {
    let env = TestEnv::new("config-reset");
    let game_dir = env.game_dir.display().to_string();
    let payload = serde_json::json!({
        "game_dir": game_dir,
        "ui_font": "My Font",
        "rotate_secs": 200,
        "wave_motion": false,
    })
    .to_string();
    let (value, output) = env.run_json(&["--json", "config", "set", "--json", &payload]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["updated"]["game_dir"],
        Value::String(game_dir.clone())
    );

    let (value, output) = env.run_json(&["--json", "config", "reset"]);
    assert_code(&output, 2);
    assert_usage_error(&value, "config.reset");
    assert!(value["error"].as_str().unwrap().contains("--yes"));

    let (value, output) =
        env.run_json(&["--json", "config", "reset", "--yes", "--keep", "game_dir"]);
    assert_code(&output, 0);
    assert_success(&value, "config.reset");
    assert_eq!(value["data"]["reset"], Value::Bool(true));
    assert!(json_strings(&value["data"]["kept"]).contains(&"game_dir".to_string()));
    assert_eq!(
        value["data"]["values"]["game_dir"],
        Value::String(game_dir.clone())
    );
    assert_eq!(
        value["data"]["values"]["ui_font"],
        Value::String("Noto Sans CJK SC".into())
    );
    assert_eq!(value["data"]["values"]["rotate_secs"], Value::from(15));
    assert_eq!(value["data"]["values"]["wave_motion"], Value::Bool(true));

    let (value, output) = env.run_json(&[
        "--json",
        "config",
        "set",
        "ui_font=My Font",
        "rotate_secs=180",
        "wave_motion=false",
    ]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["updated"]["rotate_secs"], Value::from(180));

    let (value, output) = env.run_json(&["--json", "config", "reset", "--yes"]);
    assert_code(&output, 0);
    assert_success(&value, "config.reset");
    assert_eq!(
        value["data"]["values"]["game_dir"],
        Value::String(game_dir.clone())
    );
    assert_eq!(
        value["data"]["values"]["ui_font"],
        Value::String("Noto Sans CJK SC".into())
    );
    assert_eq!(value["data"]["values"]["rotate_secs"], Value::from(15));
    assert_eq!(value["data"]["values"]["wave_motion"], Value::Bool(true));

    let (value, output) = env.run_json(&[
        "--json",
        "config",
        "set",
        "--json",
        r#"{"ui_font":"Keep Font","rotate_secs":120}"#,
    ]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["updated"]["rotate_secs"], Value::from(120));

    let (value, output) = env.run_json(&[
        "--json", "config", "reset", "--yes", "--keep", "game_dir", "--keep", "ui_font",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "config.reset");
    assert_eq!(value["data"]["values"]["game_dir"], Value::String(game_dir));
    assert_eq!(
        value["data"]["values"]["ui_font"],
        Value::String("Keep Font".into())
    );
    assert_eq!(value["data"]["values"]["rotate_secs"], Value::from(15));
}

#[test]
fn config_fonts_lists_strings_without_touching_config() {
    let env = TestEnv::new("config-fonts");
    let (value, output) = env.run_json(&["--json", "config", "fonts"]);
    assert_code(&output, 0);
    assert_success(&value, "config.fonts");
    let fonts = value["data"]["fonts"].as_array().expect("fonts array");
    assert!(!fonts.is_empty());
    assert!(
        fonts
            .iter()
            .all(|font| font.as_str().is_some_and(|name| !name.trim().is_empty()))
    );
    assert!(!env.config.exists());
}

#[test]
fn config_path_override_and_env_isolation() {
    let env = TestEnv::new("config-path");
    let env_settings = env.config.clone();
    let override_dir = env.root.join("override");
    let override_settings = override_dir.join("settings.json");

    let (value, output) = env.run_json(&["--json", "config", "set", "rotate_secs", "33"]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert!(env_settings.exists());
    assert!(
        !env.home
            .join(".config")
            .join("ww-launcher")
            .join("settings.json")
            .exists(),
        "WW_LAUNCHER_CONFIG must isolate from the home config dir"
    );

    let override_str = override_settings.to_str().unwrap();
    let (value, output) = env.run_json(&[
        "--json",
        "--config",
        override_str,
        "config",
        "set",
        "rotate_secs",
        "44",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "config.set");
    assert_eq!(value["data"]["value"], Value::from(44));
    assert_eq!(
        value["data"]["path"],
        Value::String(override_settings.display().to_string())
    );
    assert!(override_settings.exists());

    let env_stored: Value =
        serde_json::from_str(&fs::read_to_string(&env_settings).unwrap()).unwrap();
    assert_eq!(env_stored["rotate_secs"], Value::from(33));
    let override_stored: Value =
        serde_json::from_str(&fs::read_to_string(&override_settings).unwrap()).unwrap();
    assert_eq!(override_stored["rotate_secs"], Value::from(44));

    let eq_arg = format!("--config={override_str}");
    let (value, output) = env.run_json(&["--json", &eq_arg, "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_success(&value, "config.get");
    assert_eq!(value["data"]["value"], Value::from(44));

    let (value, output) = env.run_json(&["--json", "config", "get", "rotate_secs"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["value"], Value::from(33));

    let output = env.run(&["config", "list"]);
    assert_code(&output, 0);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("path:"), "stdout:\n{stdout}");
    assert!(stdout.contains("rotate_secs: 33"), "stdout:\n{stdout}");
    assert!(text(&output.stderr).is_empty());
}
