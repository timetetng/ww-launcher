use std::fs;

use serde_json::json;

use super::*;

#[test]
fn parses_status_and_formats_bytes() {
    let status = RealStatus::from_value(&json!({
        "game_dir": "/games/ww",
        "server": "bilibili",
        "game_version": "4.0.0",
        "active_tier": "hd",
        "incomplete": ["uhd", "common"],
        "disk_free_bytes": 123456789
    }))
    .unwrap();
    assert_eq!(status.server.as_deref(), Some("bilibili"));
    assert_eq!(status.incomplete, vec!["uhd", "common"]);
    assert_eq!(format_bytes(1536), "1.5 KB");
    assert_eq!(format_bytes(512), "512 B");
    assert_eq!(format_bytes(2 * 1024 * 1024 * 1024), "2.0 GB");
}

#[test]
fn parses_config_resources_and_setup() {
    let config = ConfigSnapshot::from_value(&json!({
        "config_file": "/tmp/config.json",
        "items": [{"key": "lang", "value": "zh", "source": "default", "description": "界面语言"}]
    }))
    .unwrap();
    assert_eq!(config.value("lang"), Some(&json!("zh")));

    let tiers = ResourceTier::from_values(&json!({
            "tiers": [
                {"tier": "hd", "version": "3.8.0", "state": "installed", "present": true, "active": true},
                {"tier": "sd", "state": "unfinished"}
            ]
        }))
        .unwrap();
    assert_eq!(tiers[0].tier, "HD");
    assert!(tiers[0].installed());
    assert_eq!(tiers[1].state_label(), "未完成");
}

#[test]
fn parses_backend_update_policy_fields() {
    let check = UpdateCheck::from_value(&json!({
        "update_available": false,
        "game_update_available": true,
        "game_latest_version": "4.0.1",
        "game_update_predownload": true,
        "game_update_cached": true,
        "game_update_release_kind": "patch",
        "game_update_apply_policy": "wait_until_maintenance",
        "maintenance_end": 123.0
    }))
    .unwrap();
    assert_eq!(check.game_update_release_kind, "patch");
    assert_eq!(check.game_update_apply_policy, "wait_until_maintenance");
}

#[test]
fn validates_update_channel_and_mirror_settings() {
    let mut settings = AppSettings::default();
    assert_eq!(
        config_set_value(&mut settings, "update_channel", "mirror").unwrap(),
        json!("mirror")
    );
    assert!(config_set_value(&mut settings, "update_channel", "invalid").is_err());
    assert_eq!(
        config_set_value(&mut settings, "update_github_mirror", "https://ghfast.top").unwrap(),
        json!("https://ghfast.top/")
    );
    assert_eq!(
        config_set_value(
            &mut settings,
            "update_pypi_mirror",
            "https://mirror.example/simple"
        )
        .unwrap(),
        json!("https://mirror.example/simple/")
    );
    assert!(config_set_value(&mut settings, "update_pypi_mirror", "ftp://bad").is_err());
}

#[test]
fn validates_meta_fields_batch_updates_and_wallpaper_keys() {
    let mut settings = AppSettings::default();
    let enter = config_set_value(&mut settings, "env_vars", "NO_EQUALS").unwrap_err();
    assert!(enter.contains("env_vars"));
    assert_eq!(
        config_set_value(&mut settings, "env_vars", "FOO=bar; BAR=baz").unwrap(),
        json!("FOO=bar; BAR=baz")
    );
    assert!(config_set_value(&mut settings, "resolution", "bad").is_err());
    assert_eq!(
        config_set_value(&mut settings, "resolution", "1920x1080").unwrap(),
        json!("1920x1080")
    );
    assert!(config_set_value(&mut settings, "wallpaper", "bogus").is_err());
    let err = config_set_value(&mut settings, "theme_mode", "bogus").unwrap_err();
    assert!(!err.contains("壁纸"));

    let updated = config_set_values(
        &mut settings,
        &[
            ("wave_motion".into(), "false".into()),
            ("rotate_secs".into(), "45".into()),
        ],
    )
    .unwrap();
    assert_eq!(updated["wave_motion"], json!(false));
    assert_eq!(updated["rotate_secs"], json!(45));
    assert!(!settings.wave_motion);

    let mut object = serde_json::Map::new();
    object.insert("wave_motion".into(), json!("nope"));
    assert!(config_set_json_values(&mut settings, object).is_err());

    let dir = std::env::temp_dir().join(format!("ww-model-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let image = dir.join("sample.png");
    fs::write(&image, b"not-an-image").unwrap();
    let path = fs::canonicalize(&image).unwrap().display().to_string();
    let key = format!("custom:{path}");
    let mut batch = serde_json::Map::new();
    batch.insert("custom_wallpaper_kind".into(), json!("file"));
    batch.insert("custom_wallpaper_path".into(), json!(path));
    batch.insert("wallpaper_source".into(), json!("custom"));
    batch.insert("wallpaper".into(), json!(key));
    let applied = config_set_json_values(&mut settings, batch).unwrap();
    assert_eq!(applied["wallpaper"], json!(key));
    assert!(config_set_value(&mut settings, "wallpaper", "bogus").is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_wallpaper_must_match_current_source_pool() {
    let dir =
        std::env::temp_dir().join(format!("ww-model-wallpaper-source-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let first = dir.join("one.png");
    let second = dir.join("two.png");
    fs::write(&first, b"x").unwrap();
    fs::write(&second, b"x").unwrap();
    let outside = std::env::temp_dir().join(format!(
        "ww-model-wallpaper-outside-{}.png",
        std::process::id()
    ));
    fs::write(&outside, b"x").unwrap();
    let custom_path = fs::canonicalize(&dir).unwrap().display().to_string();
    let first_key = format!("custom:{}", fs::canonicalize(&first).unwrap().display());
    let second_key = format!("custom:{}", fs::canonicalize(&second).unwrap().display());
    let outside_key = format!("custom:{}", fs::canonicalize(&outside).unwrap().display());

    let official_key = crate::wallpaper_keys::available_wallpaper_keys(&crate::wallpaper::status())
        .into_iter()
        .next()
        .expect("official wallpaper pool is not empty");
    let mut settings = AppSettings::default();
    assert_eq!(
        config_set_value(&mut settings, "wallpaper", &official_key).unwrap(),
        json!(official_key)
    );
    let err = config_set_value(&mut settings, "wallpaper", &first_key).unwrap_err();
    assert!(err.contains("wallpaper"));
    assert_eq!(settings.wallpaper.as_deref(), Some(official_key.as_str()));

    let mut batch = serde_json::Map::new();
    batch.insert("custom_wallpaper_kind".into(), json!("directory"));
    batch.insert("custom_wallpaper_path".into(), json!(custom_path));
    batch.insert("wallpaper_source".into(), json!("custom"));
    batch.insert("wallpaper".into(), json!(first_key));
    let applied = config_set_json_values(&mut settings, batch).unwrap();
    assert_eq!(applied["wallpaper"], json!(first_key));

    let err = config_set_value(&mut settings, "wallpaper", &official_key).unwrap_err();
    assert!(err.contains("wallpaper"));
    assert_eq!(settings.wallpaper.as_deref(), Some(first_key.as_str()));
    assert_eq!(settings.wallpaper_source, "custom");

    assert_eq!(
        config_set_value(&mut settings, "wallpaper", &second_key).unwrap(),
        json!(second_key)
    );
    assert_eq!(settings.wallpaper.as_deref(), Some(second_key.as_str()));
    let err = config_set_value(&mut settings, "wallpaper", &outside_key).unwrap_err();
    assert!(err.contains("wallpaper"));
    assert_eq!(settings.wallpaper.as_deref(), Some(second_key.as_str()));

    let _ = fs::remove_file(&outside);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn normalize_validates_pack_wallpaper_against_given_pack_dir_or_status() {
    let dir = std::env::temp_dir().join(format!("ww-model-pack-dir-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let mut settings = AppSettings {
        wallpaper: Some("pack:test-only".into()),
        ..AppSettings::default()
    };
    settings.normalize_with_pack_dir(&dir);
    assert_eq!(settings.wallpaper, None);

    let pack = crate::wallpaper::WallpaperPackStatus {
        installed_count: 1,
        total_count: 1,
        complete: true,
        items: vec![crate::wallpaper::WallpaperPackItem {
            order: 1,
            id: "test-only".into(),
            title: "Test".into(),
            tab: "test".into(),
            file: "test-only.jpg".into(),
            source_url: String::new(),
            width: 1,
            height: 1,
            bytes: 1,
            sha256: "0".repeat(64),
            position: String::new(),
            accent: [0, 0, 0],
            theme: None,
            path: dir.join("test-only.jpg"),
            installed: true,
        }],
        ..crate::wallpaper::WallpaperPackStatus::default()
    };
    let mut settings = AppSettings {
        wallpaper: Some("pack:test-only".into()),
        ..AppSettings::default()
    };
    settings.normalize_with_pack(&pack);
    assert_eq!(settings.wallpaper.as_deref(), Some("pack:test-only"));

    let mut defaults = AppSettings {
        rotate_secs: 1,
        ..AppSettings::default()
    };
    defaults.normalize();
    assert_eq!(defaults.rotate_secs, 5);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parses_clean_categories() {
    let categories = parse_clean_categories(&json!({
        "categories": [{
            "key": "downloads",
            "label": "预下载和补丁缓存",
            "description": "缓存",
            "targets": [{
                "key": "cache:packages",
                "label": "分包缓存",
                "cleanup": "uninstall",
                "server": "cn",
                "detail": "12 个文件",
                "usage": {"files": 2, "logical": 100, "exclusive": 80, "shared": 20},
                "blocked": null
            }]
        }]
    }))
    .unwrap();
    assert_eq!(categories[0].targets[0].usage.exclusive, 80);
    assert_eq!(categories[0].targets[0].server.as_deref(), Some("cn"));
}
