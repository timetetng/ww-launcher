mod common;

use std::fs;

use common::{
    TestEnv, assert_code, assert_runtime_error, assert_success, assert_usage_error, canonical,
    json_strings,
};
use serde_json::Value;

fn write_image(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, b"image-bytes").unwrap();
    path
}

#[test]
fn wallpaper_status_and_pack_status_are_read_only_and_isolated() {
    let env = TestEnv::new("wallpaper-status");

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.status");
    let data = &value["data"];
    assert_eq!(data["source"], Value::String("official".into()));
    assert_eq!(data["selected_key"], Value::Null);
    assert_eq!(data["custom"]["kind"], Value::Null);
    assert_eq!(data["custom"]["path"], Value::Null);
    assert_eq!(data["custom"]["image_count"], Value::from(0));
    assert_eq!(data["custom"]["images"], serde_json::json!([]));
    assert_eq!(
        json_strings(&data["available_keys"]),
        vec!["night", "jade", "amber"]
    );
    assert_eq!(
        data["pack"]["dir"],
        Value::String(env.config_dir.join("wallpapers").display().to_string())
    );
    assert_eq!(data["pack"]["installed_count"], Value::from(0));
    assert!(data["pack"]["total_count"].as_u64().is_some());
    assert!(data["pack"]["complete"].is_boolean());
    assert!(!env.config.exists(), "status must not create settings.json");

    let (value, output) = env.run_json(&["--json", "wallpaper", "pack", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.pack.status");
    assert_eq!(
        value["data"]["dir"],
        Value::String(env.config_dir.join("wallpapers").display().to_string())
    );
    assert_eq!(value["data"]["installed_count"], Value::from(0));

    let (value, output) = env.run_json(&["--json", "wallpaper", "pack", "remove"]);
    assert_code(&output, 2);
    assert_usage_error(&value, "wallpaper.pack.remove");
    assert!(value["error"].as_str().unwrap().contains("--yes"));

    let (value, output) = env.run_json(&["--json", "wallpaper", "pack", "remove", "--yes"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.pack.remove");
    assert_eq!(value["data"]["installed_count"], Value::from(0));
}

#[test]
fn wallpaper_set_file_directory_index_and_use() {
    let env = TestEnv::new("wallpaper-pool");
    let pictures = env.root.join("pictures");
    let image = write_image(&pictures, "wall.png");
    let canonical_image = canonical(&image);
    let custom_image_key = format!("custom:{}", canonical_image.display());

    let path_arg = image.to_str().unwrap();
    let (value, output) = env.run_json(&["--json", "wallpaper", "set", path_arg]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.set");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(custom_image_key.clone())
    );
    assert_eq!(value["data"]["kind"], Value::String("file".into()));
    assert_eq!(
        value["data"]["path"],
        Value::String(canonical_image.display().to_string())
    );
    assert_eq!(value["data"]["image_count"], Value::from(1));
    assert_eq!(
        json_strings(&value["data"]["images"]),
        vec!["wall.png".to_string()]
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(custom_image_key.clone())
    );
    assert_eq!(
        value["data"]["custom"]["path"],
        Value::String(canonical_image.display().to_string())
    );
    let keys = json_strings(&value["data"]["available_keys"]);
    assert!(keys.contains(&custom_image_key));
    for official in ["night", "jade", "amber"] {
        assert!(
            keys.contains(&official.to_string()),
            "missing key {official}"
        );
    }

    let directory = pictures.join("pool");
    let first = write_image(&directory, "a.jpg");
    let second = write_image(&directory, "b.PNG");
    fs::write(directory.join("note.txt"), b"not an image").unwrap();
    fs::create_dir_all(directory.join("nested")).unwrap();
    fs::write(directory.join("nested/c.png"), b"nested").unwrap();
    let canonical_dir = canonical(&directory);
    let first_key = format!("custom:{}", canonical(&first).display());
    let second_key = format!("custom:{}", canonical(&second).display());

    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "set",
        directory.to_str().unwrap(),
        "--kind",
        "directory",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.set");
    assert_eq!(value["data"]["kind"], Value::String("directory".into()));
    assert_eq!(
        value["data"]["path"],
        Value::String(canonical_dir.display().to_string())
    );
    assert_eq!(value["data"]["image_count"], Value::from(2));
    assert_eq!(
        json_strings(&value["data"]["images"]),
        vec!["a.jpg".to_string(), "b.PNG".to_string()]
    );
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(first_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "use", "--index", "1"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.use");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(second_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(second_key.clone())
    );
    assert_eq!(value["data"]["custom"]["image_count"], Value::from(2));
    assert_eq!(
        json_strings(&value["data"]["custom"]["images"]),
        vec!["a.jpg".to_string(), "b.PNG".to_string()]
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "use", "night"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.use");
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(value["data"]["selected_key"], Value::String("night".into()));

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(
        value["data"]["custom"]["path"],
        Value::String(canonical_dir.display().to_string())
    );

    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "use",
        &format!("custom:{}", canonical(&first).display()),
    ]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(value["data"]["selected_key"], Value::String(first_key));

    for bad_args in [
        vec!["--json", "wallpaper", "use", "not-a-key"],
        vec!["--json", "wallpaper", "use", "--index", "99"],
        vec!["--json", "wallpaper", "use", "pack:missing"],
    ] {
        let (value, output) = env.run_json(&bad_args);
        assert_code(&output, 2);
        assert_usage_error(&value, "wallpaper.use");
    }
}

#[test]
fn wallpaper_use_custom_path_accepts_a_new_image_or_directory() {
    let env = TestEnv::new("wallpaper-manual-path");
    let pictures = env.root.join("manual");
    let image = write_image(&pictures, "manual.png");
    let canonical_image = canonical(&image);
    let custom_key = format!("custom:{}", canonical_image.display());

    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "use",
        &format!("custom:{}", image.display()),
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.use");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(custom_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(value["data"]["selected_key"], Value::String(custom_key));
    assert_eq!(
        value["data"]["custom"]["kind"],
        Value::String("file".into())
    );
    assert_eq!(
        value["data"]["custom"]["path"],
        Value::String(canonical_image.display().to_string())
    );
    assert_eq!(value["data"]["custom"]["image_count"], Value::from(1));
    assert_eq!(
        json_strings(&value["data"]["custom"]["images"]),
        vec!["manual.png".to_string()]
    );

    let directory = env.root.join("manual-dir");
    let first = write_image(&directory, "one.webp");
    write_image(&directory, "two.gif");
    let canonical_dir = canonical(&directory);
    let first_key = format!("custom:{}", canonical(&first).display());
    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "use",
        &format!("custom:{}", directory.display()),
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.use");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(value["data"]["selected_key"], Value::String(first_key));

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["custom"]["kind"],
        Value::String("directory".into())
    );
    assert_eq!(
        value["data"]["custom"]["path"],
        Value::String(canonical_dir.display().to_string())
    );
    assert_eq!(value["data"]["custom"]["image_count"], Value::from(2));
    assert_eq!(
        json_strings(&value["data"]["custom"]["images"]),
        vec!["one.webp".to_string(), "two.gif".to_string()]
    );

    let missing = pictures.join("missing.png");
    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "use",
        &format!("custom:{}", missing.display()),
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.use");

    let (value, output) = env.run_json(&["--json", "wallpaper", "use", missing.to_str().unwrap()]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.use");
    assert!(
        value["error"]
            .as_str()
            .unwrap()
            .contains("找不到选择的图片或目录")
    );
}

#[test]
fn wallpaper_pack_and_diagnostics_follow_config_override() {
    let env = TestEnv::new("wallpaper-config-override");
    let override_dir = env.root.join("other-config");
    let override_config = override_dir.join("settings.json");
    let override_wallpapers = override_dir.join("wallpapers");
    let env_wallpapers = env.config_dir.join("wallpapers");
    fs::create_dir_all(&override_wallpapers).unwrap();
    fs::create_dir_all(&env_wallpapers).unwrap();
    let catalog: Value =
        serde_json::from_str(include_str!("../assets/wallpaper-pack.catalog.json")).unwrap();
    let first_file = catalog[0]["file"].as_str().unwrap().to_string();
    fs::write(override_wallpapers.join(&first_file), b"override").unwrap();
    fs::write(env_wallpapers.join(&first_file), b"env").unwrap();
    let override_str = override_config.to_str().unwrap();

    let (value, output) =
        env.run_json(&["--json", "--config", override_str, "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.status");
    assert_eq!(
        value["data"]["pack"]["dir"],
        Value::String(override_wallpapers.display().to_string())
    );

    let (value, output) = env.run_json(&[
        "--json",
        "--config",
        override_str,
        "wallpaper",
        "pack",
        "status",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.pack.status");
    assert_eq!(
        value["data"]["dir"],
        Value::String(override_wallpapers.display().to_string())
    );

    let (value, output) = env.run_json(&["--json", "--config", override_str, "paths"]);
    assert_code(&output, 0);
    assert_success(&value, "paths");
    assert_eq!(
        value["data"]["config"],
        Value::String(override_dir.display().to_string())
    );
    assert_eq!(
        value["data"]["settings"],
        Value::String(override_config.display().to_string())
    );
    assert_eq!(
        value["data"]["wallpaper"],
        Value::String(override_wallpapers.display().to_string())
    );
    assert_eq!(
        value["data"]["checkpoint"],
        Value::String(
            override_dir
                .join("download-checkpoint.json")
                .display()
                .to_string()
        )
    );

    let (value, output) = env.run_json(&["--json", "--config", override_str, "doctor"]);
    assert_code(&output, 0);
    assert_success(&value, "doctor");
    assert_eq!(
        value["data"]["config_path"],
        Value::String(override_config.display().to_string())
    );
    assert_eq!(
        value["data"]["wallpaper_dir"],
        Value::String(override_wallpapers.display().to_string())
    );

    let (value, output) = env.run_json(&[
        "--json",
        "--config",
        override_str,
        "wallpaper",
        "pack",
        "remove",
        "--yes",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.pack.remove");
    assert!(!override_wallpapers.join(&first_file).exists());
    assert!(
        env_wallpapers.join(&first_file).exists(),
        "override pack remove must not touch the environment config pack directory"
    );
}

#[test]
fn wallpaper_use_custom_directory_with_index_selects_image() {
    let env = TestEnv::new("wallpaper-custom-index");
    let directory = env.root.join("pool-index");
    write_image(&directory, "a.jpg");
    let second = write_image(&directory, "b.PNG");
    let second_key = format!("custom:{}", canonical(&second).display());

    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "use",
        &format!("custom:{}", directory.display()),
        "--index",
        "1",
    ]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.use");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(second_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["selected_key"], Value::String(second_key));
    assert_eq!(value["data"]["custom"]["image_count"], Value::from(2));
    assert_eq!(
        json_strings(&value["data"]["custom"]["images"]),
        vec!["a.jpg".to_string(), "b.PNG".to_string()]
    );
}

#[test]
fn wallpaper_source_switching_and_remove_preserve_user_files() {
    let env = TestEnv::new("wallpaper-source-remove");

    let (value, output) = env.run_json(&["--json", "wallpaper", "source", "custom"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.source");
    assert!(
        !env.config.exists(),
        "failed source switch must not create config"
    );

    let pictures = env.root.join("source");
    let image = write_image(&pictures, "keep.png");
    let canonical_image = canonical(&image);
    let custom_key = format!("custom:{}", canonical_image.display());
    let (value, output) = env.run_json(&["--json", "wallpaper", "set", image.to_str().unwrap()]);
    assert_code(&output, 0);
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(custom_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "source", "official"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.source");
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(value["data"]["selected_key"], Value::String("night".into()));
    assert_eq!(
        value["data"]["custom"]["path"],
        Value::String(canonical_image.display().to_string())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "source", "custom"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.source");
    assert_eq!(value["data"]["source"], Value::String("custom".into()));
    assert_eq!(
        value["data"]["selected_key"],
        Value::String(custom_key.clone())
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "remove"]);
    assert_code(&output, 2);
    assert_usage_error(&value, "wallpaper.remove");
    assert!(value["error"].as_str().unwrap().contains("--yes"));

    let (value, output) = env.run_json(&["--json", "wallpaper", "remove", "--yes"]);
    assert_code(&output, 0);
    assert_success(&value, "wallpaper.remove");
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(value["data"]["selected_key"], Value::Null);
    assert_eq!(value["data"]["custom"]["kind"], Value::Null);
    assert_eq!(value["data"]["custom"]["path"], Value::Null);
    assert_eq!(value["data"]["custom"]["image_count"], Value::from(0));
    assert_eq!(
        json_strings(&value["data"]["available_keys"]),
        vec!["night", "jade", "amber"]
    );
    assert!(
        image.exists(),
        "wallpaper remove must not delete source files"
    );

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(value["data"]["custom"]["path"], Value::Null);

    // Invalid paths and unsupported files fail at runtime without changing config.
    let missing = pictures.join("missing.png");
    let (value, output) = env.run_json(&["--json", "wallpaper", "set", missing.to_str().unwrap()]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.set");

    let text_file = pictures.join("note.txt");
    fs::write(&text_file, b"text").unwrap();
    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "set",
        text_file.to_str().unwrap(),
        "--kind",
        "file",
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.set");

    let empty_dir = pictures.join("empty");
    fs::create_dir_all(&empty_dir).unwrap();
    let (value, output) = env.run_json(&[
        "--json",
        "wallpaper",
        "set",
        empty_dir.to_str().unwrap(),
        "--kind",
        "directory",
    ]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "wallpaper.set");

    let (value, output) = env.run_json(&["--json", "wallpaper", "status"]);
    assert_code(&output, 0);
    assert_eq!(value["data"]["source"], Value::String("official".into()));
    assert_eq!(value["data"]["custom"]["path"], Value::Null);
}
