#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::args::parse_args;
use super::commands::config::run_config_at;
use super::commands::diagnostics::{execute_backend_doctor, execute_doctor, execute_paths};
use super::commands::execute;
use super::commands::wallpaper::execute_wallpaper;
use super::output::*;
use super::run_with_io;
use super::support::*;
use super::types::*;
use crate::transfer;
use crate::wallpaper;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn parses_commands_and_global_options() {
    let parsed = parse_args(&args(&["--json", "--game-dir", "/tmp/game", "status"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: true,
                game_dir: Some("/tmp/game".into()),
                config: None,
            },
            Command::Status
        )
    );
    let parsed = parse_args(&args(&["game", "launch", "--tier", "UHD", "--json"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: true,
                game_dir: None,
                config: None,
            },
            Command::Game(GameCmd::Launch {
                tier: Some("uhd".into()),
            })
        )
    );
    let parsed = parse_args(&args(&[
        "resource",
        "install",
        "HD",
        "--force-md5",
        "--config-url",
        "https://example.invalid/cfg",
    ]))
    .unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: false,
                game_dir: None,
                config: None,
            },
            Command::Resource(ResourceCmd::Install {
                tier: "hd".into(),
                force: false,
                force_md5: Some(true),
                config_url: Some("https://example.invalid/cfg".into()),
            })
        )
    );
    let parsed = parse_args(&args(&["clean", "delete", "cache", "logs", "--yes"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: false,
                game_dir: None,
                config: None,
            },
            Command::Clean(CleanCmd::Delete {
                keys: vec!["cache".into(), "logs".into()],
                yes: true,
            })
        )
    );
}

#[test]
fn parses_help_version_and_nested_commands() {
    assert_eq!(parse_args(&args(&["--help"])).unwrap(), Parsed::Help);
    assert_eq!(parse_args(&args(&["help"])).unwrap(), Parsed::Help);
    assert_eq!(parse_args(&args(&["--version"])).unwrap(), Parsed::Version);
    let parsed = parse_args(&args(&["wallpaper", "pack", "remove", "--yes"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: false,
                game_dir: None,
                config: None,
            },
            Command::Wallpaper(WallpaperCmd::Pack(PackCmd::Remove { yes: true }))
        )
    );
}

#[test]
fn rejects_bad_arguments() {
    let cases: &[&[&str]] = &[
        &[],
        &["nope"],
        &["status", "extra"],
        &["--game-dir"],
        &["--unknown", "status"],
        &["game"],
        &["game", "launch", "--tier", "4k"],
        &["game", "download", "--server", "tw"],
        &["game", "log", "--tail", "x"],
        &["runtime", "install", "--proton"],
        &["resource", "install"],
        &["resource", "remove", "hd", "--yes", "--force"],
        &["clean", "delete"],
        &["server", "switch", "cn", "--cache-mode"],
        &["config", "set", "foo"],
        &["config", "get"],
        &["wallpaper", "set"],
        &["wallpaper", "set", "x", "--kind", "video"],
        &["wallpaper", "use"],
        &["wallpaper", "use", "--index", "x"],
        &["wallpaper", "use", "night", "--index", "0"],
        &["wallpaper", "source", "other"],
        &["wallpaper", "pack"],
        &["backend", "update", "--no"],
        &["backend", "config"],
        &["backend", "config", "set", "key"],
        &["config", "set", "--json"],
        &["config", "reset", "--keep"],
        &["--config"],
        &["doctor", "extra"],
        &["backend", "ping", "extra"],
        &["paths", "backend"],
        &["self-update", "--bad"],
        &["kurobbs"],
        &["kurobbs", "nope"],
        &["kurobbs", "login", "--token"],
        &["kurobbs", "login", "--bad"],
        &["kurobbs", "status", "extra"],
        &["kurobbs", "daily", "extra"],
        &["kurobbs", "sync", "extra"],
        &["kurobbs", "icons", "extra"],
        &["kurobbs", "icons", "--bad"],
        &["kurobbs", "icons", "--prune", "extra"],
        &["kurobbs", "icons", "--all", "--prune"],
        &["kurobbs", "icons", "--all", "extra"],
    ];
    for case in cases {
        let error = parse_args(&args(case)).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Usage, "case: {case:?}");
    }
}

#[test]
fn destructive_commands_require_yes() {
    for case in [
        vec!["game", "stop"],
        vec!["game", "discard-pending"],
        vec!["resource", "remove", "hd"],
        vec!["clean", "delete", "cache"],
        vec!["server", "switch", "cn"],
        vec!["wallpaper", "remove"],
        vec!["wallpaper", "pack", "remove"],
        vec!["backend", "update"],
        vec!["backend", "install"],
        vec!["config", "reset"],
        vec!["game", "update"],
    ] {
        let parsed = parse_args(&args(&case)).unwrap();
        let Parsed::Run(global, command) = parsed else {
            panic!("expected command");
        };
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let io = CliIo::new(global.json, &mut stdout, &mut stderr);
        let error = execute(global, command, &io).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Usage, "case: {case:?}");
        assert!(error.message.contains("--yes"), "case: {case:?}");
    }
}

#[test]
fn renders_json_and_human_output() {
    let success = success_json("status", json!({"server": "cn", "running": false}));
    assert_eq!(success["ok"], json!(true));
    assert_eq!(success["command"], json!("status"));
    assert_eq!(success["data"]["server"], json!("cn"));

    let error = CliError::usage("bad args");
    let payload = error_json("config.get", &error);
    assert_eq!(payload["ok"], json!(false));
    assert_eq!(payload["error"], json!("bad args"));
    assert_eq!(payload["kind"], json!("usage"));

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    {
        let io = CliIo::new(true, &mut stdout, &mut stderr);
        emit_success(
            &io,
            "config.get",
            json!({"key": "wave_motion", "value": true}),
        );
        emit_error(&io, "config.get", &error);
    }
    let output = String::from_utf8(stdout).unwrap();
    let lines: Vec<&str> = output.lines().collect();
    assert_eq!(lines.len(), 2);
    let first: Value = serde_json::from_str(lines[0]).unwrap();
    let second: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(first["ok"], json!(true));
    assert_eq!(second["ok"], json!(false));
    assert!(stderr.is_empty());

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    {
        let io = CliIo::new(false, &mut stdout, &mut stderr);
        emit_success(&io, "test", json!({"flag": true, "items": [1, 2]}));
    }
    let human = String::from_utf8(stdout).unwrap();
    assert!(human.contains("flag: true"));
    assert!(human.contains("- 1"));
}

#[test]
fn writes_progress_to_stderr_only() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    {
        let io = CliIo::new(true, &mut stdout, &mut stderr);
        io.log("info", "hello");
        io.progress(
            1,
            Some("download"),
            "pack",
            1.0,
            Some(2.0),
            Some(3.0),
            "updated",
        );
    }
    assert!(stdout.is_empty());
    let text = String::from_utf8(stderr).unwrap();
    let events: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["type"], json!("log"));
    assert_eq!(events[1]["type"], json!("progress"));
    assert_eq!(events[1]["label"], json!("pack"));
}

#[test]
fn config_flow_handles_set_get_invalid_and_unset() {
    let path = std::env::temp_dir().join(format!(
        "ww-launcher-cli-config-test-{}.json",
        std::process::id()
    ));
    let _ = fs::remove_file(&path);

    let listed = run_config_at(ConfigCmd::List, &path).unwrap();
    assert_eq!(listed["values"]["rotate_secs"], json!(15));

    let set = run_config_at(
        ConfigCmd::Set {
            pairs: vec![("rotate_secs".into(), "999".into())],
            json: None,
        },
        &path,
    )
    .unwrap();
    assert_eq!(set["value"], json!(300));
    let got = run_config_at(
        ConfigCmd::Get {
            key: "rotate_secs".into(),
        },
        &path,
    )
    .unwrap();
    assert_eq!(got["value"], json!(300));

    let invalid = run_config_at(
        ConfigCmd::Set {
            pairs: vec![("rotate_secs".into(), "abc".into())],
            json: None,
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(invalid.kind, ErrorKind::Runtime);
    assert!(invalid.message.contains("rotate_secs"));

    let unknown = run_config_at(
        ConfigCmd::Get {
            key: "missing".into(),
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(unknown.kind, ErrorKind::Runtime);

    let unset = run_config_at(
        ConfigCmd::Unset {
            key: "rotate_secs".into(),
        },
        &path,
    )
    .unwrap();
    assert_eq!(unset["unset"], json!(true));
    assert_eq!(unset["effective_value"], json!(15));

    let dependent = run_config_at(
        ConfigCmd::Set {
            pairs: vec![("custom_wallpaper_path".into(), "/tmp/a.png".into())],
            json: None,
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(dependent.kind, ErrorKind::Runtime);
    assert!(dependent.message.contains("custom_wallpaper_path"));
    let unchanged = run_config_at(
        ConfigCmd::Get {
            key: "custom_wallpaper_path".into(),
        },
        &path,
    )
    .unwrap();
    assert_eq!(unchanged["value"], Value::Null);

    let _ = fs::remove_file(&path);
}

#[test]
fn pack_output_uses_count_field_names() {
    let value = pack_json(&wallpaper::WallpaperPackStatus::default());
    assert_eq!(value["installed_count"], json!(0));
    assert_eq!(value["total_count"], json!(0));
    assert!(value.get("installed").is_none());
    assert!(value.get("total").is_none());
}

#[test]
fn usage_error_exits_nonzero_with_json_on_stdout() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_io(
        args(&["--json", "game", "launch", "--tier", "4k"]),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 2);
    let payload: Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(payload["ok"], json!(false));
    assert_eq!(payload["kind"], json!("usage"));
    assert!(stderr.is_empty());
}

#[test]
fn runtime_error_exits_nonzero_with_human_message() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_io(
        args(&["config", "get", "missing_key"]),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(String::from_utf8(stderr).unwrap().contains("未知配置项"));
}

#[test]
fn help_and_version_exit_zero() {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_io(args(&["--help"]), &mut stdout, &mut stderr);
    assert_eq!(code, 0);
    let help = String::from_utf8(stdout).unwrap();
    assert!(help.contains("ww-launcher"));
    assert!(help.contains("--json 可放在任意位置"));
    assert!(help.contains("--game-dir 与 --config 必须写在子命令之前"));

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_io(args(&["--json", "--help"]), &mut stdout, &mut stderr);
    assert_eq!(code, 0);
    let payload: Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(payload["ok"], json!(true));
    assert_eq!(payload["command"], json!("help"));
    assert!(
        payload["data"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("ww-launcher"))
    );
    assert!(stderr.is_empty());

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = run_with_io(args(&["--json", "--version"]), &mut stdout, &mut stderr);
    assert_eq!(code, 0);
    let payload: Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(payload["ok"], json!(true));
    assert_eq!(payload["command"], json!("version"));
}

fn temp_path(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ww-launcher-cli-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_global(config: Option<PathBuf>) -> Global {
    Global {
        json: false,
        game_dir: None,
        config: config.map(|path| path.display().to_string()),
    }
}

#[test]
fn parses_new_commands_options_and_config_path() {
    let parsed = parse_args(&args(&["--config", "/tmp/s.json", "status"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: false,
                game_dir: None,
                config: Some("/tmp/s.json".into()),
            },
            Command::Status
        )
    );
    let parsed = parse_args(&args(&["wallpaper", "use", "custom:/tmp/a.png"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            test_global(None),
            Command::Wallpaper(WallpaperCmd::Use {
                key: Some("custom:/tmp/a.png".into()),
                index: None,
            })
        )
    );
    let parsed = parse_args(&args(&[
        "wallpaper",
        "use",
        "custom:/tmp/a.png",
        "--index",
        "1",
    ]))
    .unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            test_global(None),
            Command::Wallpaper(WallpaperCmd::Use {
                key: Some("custom:/tmp/a.png".into()),
                index: Some(1),
            })
        )
    );
    let parsed = parse_args(&args(&["wallpaper", "use", "--index", "2"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            test_global(None),
            Command::Wallpaper(WallpaperCmd::Use {
                key: None,
                index: Some(2),
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["wallpaper", "source", "official"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Wallpaper(WallpaperCmd::Source {
                source: "official".into(),
            })
        )
    );
    for (case, expected) in [
        (vec!["game", "gacha"], Command::Game(GameCmd::Gacha)),
        (vec!["game", "pending"], Command::Game(GameCmd::Pending)),
        (vec!["game", "resume"], Command::Game(GameCmd::Resume)),
        (
            vec!["game", "discard-pending", "--yes"],
            Command::Game(GameCmd::DiscardPending { yes: true }),
        ),
    ] {
        assert_eq!(
            parse_args(&args(&case)).unwrap(),
            Parsed::Run(test_global(None), expected)
        );
    }
    assert_eq!(
        parse_args(&args(&[
            "config",
            "set",
            "wave_motion=false",
            "rotate_secs=30",
        ]))
        .unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Config(ConfigCmd::Set {
                pairs: vec![
                    ("wave_motion".into(), "false".into()),
                    ("rotate_secs".into(), "30".into()),
                ],
                json: None,
            })
        )
    );
    assert_eq!(
        parse_args(&args(&[
            "--json",
            "config",
            "set",
            "--json",
            "{\"wave_motion\":false}",
        ]))
        .unwrap(),
        Parsed::Run(
            Global {
                json: true,
                game_dir: None,
                config: None,
            },
            Command::Config(ConfigCmd::Set {
                pairs: Vec::new(),
                json: Some("{\"wave_motion\":false}".into()),
            })
        )
    );
    for raw in ["[1,2]", "not-json", "--json"] {
        assert_eq!(
            parse_args(&args(&["config", "set", "--json", raw])).unwrap(),
            Parsed::Run(
                Global {
                    json: false,
                    game_dir: None,
                    config: None,
                },
                Command::Config(ConfigCmd::Set {
                    pairs: Vec::new(),
                    json: Some(raw.into()),
                })
            )
        );
    }
    assert_eq!(
        parse_args(&args(&[
            "config",
            "reset",
            "--yes",
            "--keep",
            "game_dir,ui_font",
        ]))
        .unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Config(ConfigCmd::Reset {
                yes: true,
                keep: vec!["game_dir".into(), "ui_font".into()],
            })
        )
    );
    assert_eq!(
        parse_args(&args(&[
            "config", "reset", "--yes", "--keep", "game_dir", "--keep", "ui_font",
        ]))
        .unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Config(ConfigCmd::Reset {
                yes: true,
                keep: vec!["game_dir".into(), "ui_font".into()],
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["config", "fonts"])).unwrap(),
        Parsed::Run(test_global(None), Command::Config(ConfigCmd::Fonts))
    );
    assert_eq!(
        parse_args(&args(&["backend", "config", "set", "lang", "zh"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Backend(BackendCmd::Config(BackendConfigCmd::Set {
                key: "lang".into(),
                value: "zh".into(),
            }))
        )
    );
    assert_eq!(
        parse_args(&args(&["backend", "install", "--yes"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Backend(BackendCmd::Install { yes: true })
        )
    );
    assert_eq!(
        parse_args(&args(&["backend", "ping"])).unwrap(),
        Parsed::Run(test_global(None), Command::Backend(BackendCmd::Ping))
    );
    assert_eq!(
        parse_args(&args(&["doctor"])).unwrap(),
        Parsed::Run(test_global(None), Command::Doctor)
    );
    assert_eq!(
        parse_args(&args(&["backend", "doctor"])).unwrap(),
        Parsed::Run(test_global(None), Command::Backend(BackendCmd::Doctor))
    );
    assert_eq!(
        parse_args(&args(&["paths", "--open", "backend"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Paths {
                open: true,
                target: Some("backend".into()),
            }
        )
    );
    assert_eq!(
        parse_args(&args(&["self-update", "--check"])).unwrap(),
        Parsed::Run(test_global(None), Command::SelfUpdate { check: true })
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "status"])).unwrap(),
        Parsed::Run(test_global(None), Command::Kurobbs(KurobbsCmd::Status))
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "daily"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Daily { role: None })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "daily", "--role", "100000002"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Daily {
                role: Some("100000002".into()),
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "daily", "--role=100000003"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Daily {
                role: Some("100000003".into()),
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "sync"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Sync { role: None })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "sync", "--role=100000003"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Sync {
                role: Some("100000003".into()),
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "icons"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Icons {
                prune: false,
                all: false
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "icons", "--prune"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Icons {
                prune: true,
                all: false
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "icons", "--all"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Icons {
                prune: false,
                all: true
            })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "login"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Login { token: None })
        )
    );
    assert_eq!(
        parse_args(&args(&["kurobbs", "login", "--token", "abc"])).unwrap(),
        Parsed::Run(
            test_global(None),
            Command::Kurobbs(KurobbsCmd::Login {
                token: Some("abc".into()),
            })
        )
    );
}

#[test]
fn kurobbs_login_token_and_status_redact_secret() {
    let dir = temp_path("kurobbs");
    let config_path = dir.join("settings.json");
    let global = test_global(Some(config_path));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    {
        struct RoleListMock;
        impl ww_launcher::kurobbs::http::Transport for RoleListMock {
            fn post_form(
                &self,
                request: &ww_launcher::kurobbs::http::HttpRequest,
            ) -> Result<String, String> {
                if request.url.ends_with("/gamer/role/list") {
                    return Ok(r#"{"code":0,"msg":"请求成功","data":[]}"#.into());
                }
                Err("unexpected url".into())
            }
        }
        let settings_path = global.settings_path();
        let config_file = ww_launcher::kurobbs::config::config_path(&settings_path);
        let io = CliIo::new(true, &mut stdout, &mut stderr);
        let saved = super::commands::kurobbs::login_with_transport(
            &config_file,
            &settings_path,
            Some("very-secret-token".into()),
            &io,
            &RoleListMock,
        )
        .unwrap();
        assert_eq!(saved["logged_in"], json!(true));
        assert_eq!(saved["method"], json!("token"));
        assert!(!saved.to_string().contains("very-secret-token"));

        let status = execute(global.clone(), Command::Kurobbs(KurobbsCmd::Status), &io).unwrap();
        assert_eq!(status["logged_in"], json!(true));
        assert!(!status.to_string().contains("very-secret-token"));
    }
    let file = dir.join("kurobbs.json");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("very-secret-token"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn kurobbs_daily_without_login_is_runtime_error() {
    let dir = temp_path("kurobbs-nologin");
    let global = test_global(Some(dir.join("settings.json")));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let io = CliIo::new(false, &mut stdout, &mut stderr);
    let error = execute(
        global,
        Command::Kurobbs(KurobbsCmd::Daily { role: None }),
        &io,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("尚未登录"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn batch_config_validates_resets_and_lists_fonts() {
    let dir = temp_path("batch-config");
    let path = dir.join("settings.json");

    let batch = run_config_at(
        ConfigCmd::Set {
            pairs: vec![
                ("wave_motion".into(), "false".into()),
                ("rotate_secs".into(), "45".into()),
                ("game_dir".into(), "/tmp/game".into()),
            ],
            json: None,
        },
        &path,
    )
    .unwrap();
    assert_eq!(batch["updated"]["wave_motion"], json!(false));
    assert_eq!(batch["updated"]["game_dir"], json!("/tmp/game"));

    let json_batch = run_config_at(
        ConfigCmd::Set {
            pairs: Vec::new(),
            json: Some("{\"wave_motion\":true,\"rotate_secs\":20}".into()),
        },
        &path,
    )
    .unwrap();
    assert_eq!(json_batch["updated"]["rotate_secs"], json!(20));

    for (key, value) in [
        ("env_vars", "NO_EQUALS"),
        ("resolution", "1920"),
        ("wallpaper", "bogus"),
    ] {
        let error = run_config_at(
            ConfigCmd::Set {
                pairs: vec![(key.into(), value.into())],
                json: None,
            },
            &path,
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime, "key: {key}");
        assert!(error.message.contains(key), "key: {key}");
    }
    let error = run_config_at(
        ConfigCmd::Set {
            pairs: Vec::new(),
            json: Some("[1,2]".into()),
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("JSON 对象"));
    let error = run_config_at(
        ConfigCmd::Set {
            pairs: Vec::new(),
            json: Some("not-json".into()),
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    assert!(error.message.contains("JSON"));

    let reset_without_yes = run_config_at(
        ConfigCmd::Reset {
            yes: false,
            keep: vec!["game_dir".into()],
        },
        &path,
    )
    .unwrap_err();
    assert_eq!(reset_without_yes.kind, ErrorKind::Usage);

    let reset = run_config_at(
        ConfigCmd::Reset {
            yes: true,
            keep: vec!["game_dir".into()],
        },
        &path,
    )
    .unwrap();
    assert_eq!(reset["values"]["game_dir"], json!("/tmp/game"));
    assert_eq!(reset["values"]["wave_motion"], json!(true));
    assert_eq!(reset["values"]["rotate_secs"], json!(15));

    run_config_at(
        ConfigCmd::Set {
            pairs: vec![("rotate_secs".into(), "45".into())],
            json: None,
        },
        &path,
    )
    .unwrap();
    let reset_multiple = run_config_at(
        ConfigCmd::Reset {
            yes: true,
            keep: vec!["game_dir".into(), "rotate_secs".into()],
        },
        &path,
    )
    .unwrap();
    assert_eq!(reset_multiple["values"]["game_dir"], json!("/tmp/game"));
    assert_eq!(reset_multiple["values"]["rotate_secs"], json!(45));
    assert_eq!(reset_multiple["values"]["wave_motion"], json!(true));

    let fonts = run_config_at(ConfigCmd::Fonts, &path).unwrap();
    let fonts = fonts["fonts"].as_array().unwrap();
    assert!(fonts.iter().any(|font| font == "Noto Sans CJK SC"));
    assert!(fonts.iter().any(|font| font == "JetBrainsMono NF"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wallpaper_custom_pool_use_source_and_status_flow() {
    let dir = temp_path("wallpaper");
    let config_path = dir.join("settings.json");
    let image = dir.join("custom.png");
    fs::write(&image, b"x").unwrap();
    let canonical = fs::canonicalize(&image).unwrap();
    let custom_key = format!("custom:{}", canonical.display());
    let global = test_global(Some(config_path));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let io = CliIo::new(false, &mut stdout, &mut stderr);

    let set = execute_wallpaper(
        &global,
        WallpaperCmd::Set {
            path: canonical.display().to_string(),
            kind: None,
        },
        &io,
    )
    .unwrap();
    assert_eq!(set["source"], json!("custom"));
    assert_eq!(set["selected_key"], json!(custom_key));
    assert_eq!(set["image_count"], json!(1));

    let status = execute_wallpaper(&global, WallpaperCmd::Status, &io).unwrap();
    assert!(
        status["available_keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|key| key == &json!(custom_key))
    );

    let by_index = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: None,
            index: Some(0),
        },
        &io,
    )
    .unwrap();
    assert_eq!(by_index["selected_key"], json!(custom_key));
    assert_eq!(by_index["source"], json!("custom"));

    let official = execute_wallpaper(
        &global,
        WallpaperCmd::Source {
            source: "official".into(),
        },
        &io,
    )
    .unwrap();
    assert_eq!(official["source"], json!("official"));
    assert_eq!(
        official["custom"]["path"],
        json!(canonical.display().to_string())
    );
    assert!(
        official["available_keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|key| key == &json!(custom_key))
    );

    let back = execute_wallpaper(
        &global,
        WallpaperCmd::Source {
            source: "custom".into(),
        },
        &io,
    )
    .unwrap();
    assert_eq!(back["source"], json!("custom"));
    assert_eq!(back["selected_key"], json!(custom_key));

    let error = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some("custom:/missing.png".into()),
            index: None,
        },
        &io,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Runtime);
    let error = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: None,
            index: Some(99),
        },
        &io,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Usage);

    let remove = execute_wallpaper(&global, WallpaperCmd::Remove { yes: true }, &io).unwrap();
    assert_eq!(remove["custom"]["path"], Value::Null);
    assert_eq!(remove["source"], json!("official"));
    assert_eq!(remove["selected_key"], Value::Null);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wallpaper_use_accepts_direct_local_paths() {
    let dir = temp_path("wallpaper-direct");
    let config_path = dir.join("settings.json");
    let image = dir.join("direct.png");
    fs::write(&image, b"x").unwrap();
    let image_dir = dir.join("pool");
    fs::create_dir_all(&image_dir).unwrap();
    for name in ["b.png", "a.png"] {
        fs::write(image_dir.join(name), b"x").unwrap();
    }
    let global = test_global(Some(config_path));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let io = CliIo::new(false, &mut stdout, &mut stderr);
    let canonical = fs::canonicalize(&image).unwrap();
    let custom_key = format!("custom:{}", canonical.display());

    let used = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some(image.display().to_string()),
            index: None,
        },
        &io,
    )
    .unwrap();
    assert_eq!(used["source"], json!("custom"));
    assert_eq!(used["selected_key"], json!(custom_key));
    assert_eq!(used["kind"], json!("file"));
    assert_eq!(used["image_count"], json!(1));

    let prefixed = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some(format!("custom:{}", image_dir.display())),
            index: None,
        },
        &io,
    )
    .unwrap();
    assert_eq!(prefixed["source"], json!("custom"));
    assert_eq!(prefixed["kind"], json!("directory"));
    assert_eq!(prefixed["image_count"], json!(2));
    assert_eq!(prefixed["images"], json!(["a.png", "b.png"]));

    let indexed = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some(format!("custom:{}", image_dir.display())),
            index: Some(1),
        },
        &io,
    )
    .unwrap();
    assert_eq!(indexed["source"], json!("custom"));
    assert_eq!(
        indexed["selected_key"],
        json!(format!(
            "custom:{}",
            fs::canonicalize(image_dir.join("b.png")).unwrap().display()
        ))
    );

    let error = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some(format!("custom:{}", image_dir.display())),
            index: Some(2),
        },
        &io,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Usage);

    let error = execute_wallpaper(
        &global,
        WallpaperCmd::Use {
            key: Some("missing-key".into()),
            index: None,
        },
        &io,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Usage);
    for key in ["/missing/wallpaper.png", "custom:/missing/wallpaper.png"] {
        let error = execute_wallpaper(
            &global,
            WallpaperCmd::Use {
                key: Some(key.into()),
                index: None,
            },
            &io,
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Runtime, "key: {key}");
        assert!(error.message.contains("找不到"), "key: {key}");
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backend_config_value_and_diagnostic_paths() {
    assert_eq!(parse_backend_config_value("zh"), json!("zh"));
    assert_eq!(parse_backend_config_value("  hello "), json!("hello"));
    assert_eq!(parse_backend_config_value("true"), json!(true));
    assert_eq!(parse_backend_config_value("123"), json!(123));
    assert_eq!(parse_backend_config_value("{\"a\":1}"), json!({"a": 1}));

    let dir = temp_path("paths");
    let config_path = dir.join("settings.json");
    run_config_at(
        ConfigCmd::Set {
            pairs: vec![("game_dir".into(), "/tmp/ww-game".into())],
            json: None,
        },
        &config_path,
    )
    .unwrap();
    let global = test_global(Some(config_path.clone()));
    let paths = execute_paths(&global, false, None).unwrap();
    assert_eq!(paths["config"], json!(dir.display().to_string()));
    assert_eq!(paths["settings"], json!(config_path.display().to_string()));
    assert_eq!(paths["game"], json!("/tmp/ww-game"));
    assert_eq!(
        paths["wallpaper"],
        json!(dir.join("wallpapers").display().to_string())
    );
    assert!(
        paths["backend"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert!(paths["log"].as_str().is_some_and(|value| !value.is_empty()));

    let error = execute_paths(&global, true, Some("missing")).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Usage);

    let doctor = execute_backend_doctor(&global).unwrap();
    assert!(
        doctor["program"]
            .as_str()
            .is_some_and(|value| !value.is_empty())
    );
    assert!(doctor["is_managed"].is_boolean());
    assert_eq!(
        doctor["config_path"],
        json!(config_path.display().to_string())
    );
    assert_eq!(doctor["game_dir"], json!("/tmp/ww-game"));
    assert_eq!(
        doctor["wallpaper_dir"],
        json!(dir.join("wallpapers").display().to_string())
    );
    assert!(doctor.get("stderr_tail").is_some());

    let full = execute_doctor(&global).unwrap();
    assert_eq!(
        full["config_path"],
        json!(config_path.display().to_string())
    );
    assert_eq!(
        full["environment"]["version"],
        json!(env!("CARGO_PKG_VERSION"))
    );
    assert!(full["environment"]["os"].is_string());
    assert!(full["environment"]["arch"].is_string());
    assert!(full["tools"]["curl"].is_boolean());
    assert!(full["tools"]["python3"].is_boolean());
    assert!(full["runtime"]["prefix_dir"].is_string());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn pending_json_serializes_checkpoint_or_null() {
    assert_eq!(pending_json(None), Value::Null);
    let checkpoint = transfer::DownloadCheckpoint {
        schema: 1,
        action: "sync".into(),
        label: "校验".into(),
        ..transfer::DownloadCheckpoint::default()
    };
    let value = pending_json(Some(checkpoint.clone()));
    assert_eq!(value["action"], json!("sync"));
    assert_eq!(value["label"], json!("校验"));

    let dir = temp_path("pending");
    let config = dir.join("settings.json");
    let checkpoint_path = dir.join("download-checkpoint.json");
    transfer::save_pending_at(&checkpoint, &checkpoint_path).unwrap();
    let global = test_global(Some(config));
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let io = CliIo::new(false, &mut stdout, &mut stderr);
    let pending = execute(global.clone(), Command::Game(GameCmd::Pending), &io).unwrap();
    assert_eq!(pending["pending"]["action"], json!("sync"));
    assert_eq!(
        pending["path"],
        json!(checkpoint_path.display().to_string())
    );
    let discarded = execute(
        global,
        Command::Game(GameCmd::DiscardPending { yes: true }),
        &io,
    )
    .unwrap();
    assert_eq!(discarded["discarded"], json!(true));
    assert_eq!(discarded["had_pending"], json!(true));
    assert!(!checkpoint_path.exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parses_gacha_commands() {
    let parsed = parse_args(&args(&["gacha", "import", "/tmp/a.json"])).unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: false,
                game_dir: None,
                config: None,
            },
            Command::Gacha(GachaCmd::Import {
                file: "/tmp/a.json".into()
            })
        )
    );
    let parsed = parse_args(&args(&[
        "gacha",
        "url",
        "https://example.test/record?a=1&b=2",
        "--json",
    ]))
    .unwrap();
    assert_eq!(
        parsed,
        Parsed::Run(
            Global {
                json: true,
                game_dir: None,
                config: None,
            },
            Command::Gacha(GachaCmd::Url {
                url: "https://example.test/record?a=1&b=2".into()
            })
        )
    );
    assert!(matches!(
        parse_args(&args(&["gacha", "sync"])).unwrap(),
        Parsed::Run(_, Command::Gacha(GachaCmd::Sync))
    ));
    assert!(matches!(
        parse_args(&args(&["gacha", "stats", "--json"])).unwrap(),
        Parsed::Run(_, Command::Gacha(GachaCmd::Stats))
    ));
    assert_eq!(
        parse_args(&args(&["gacha"])).unwrap_err().kind,
        ErrorKind::Usage
    );
    assert_eq!(
        parse_args(&args(&["gacha", "import"])).unwrap_err().kind,
        ErrorKind::Usage
    );
    assert_eq!(
        parse_args(&args(&["gacha", "url"])).unwrap_err().kind,
        ErrorKind::Usage
    );
    assert_eq!(
        parse_args(&args(&["gacha", "sync", "extra"]))
            .unwrap_err()
            .kind,
        ErrorKind::Usage
    );
}
