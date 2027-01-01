    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    static NEXT_SCRIPT: AtomicU64 = AtomicU64::new(1);

    const MOCK_SERVER: &str = r#"
import json
import sys


def send(payload):
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


send({"event": "ready", "protocol": 1, "version": "9.9.9"})
for raw in sys.stdin:
    line = raw.strip()
    if not line:
        continue
    request = json.loads(line)
    request_id = request.get("id")
    method = request.get("method")
    params = request.get("params") or {}
    if method == "config" and params.get("key") == "bad":
        send({"id": request_id, "ok": False, "error": {"code": "config_error", "message": "bad key"}})
        continue
    if method == "download":
        send({"event": "log", "id": request_id, "level": "info", "message": "started"})
        send({"event": "progress", "id": request_id, "task_id": 7, "kind": "download", "label": "pack", "completed": 1.5, "total": 3.0, "speed": 2.0, "state": "updated"})
        send({"event": "progress", "id": request_id, "task_id": 7, "kind": "download", "label": "pack", "completed": 3.0, "total": 3.0, "speed": 2.0, "state": "removed"})
    send({"id": request_id, "ok": True, "result": {"method": method, "params": params}})
"#;

    struct Mock {
        client: BackendClient,
        script: PathBuf,
    }

    impl Drop for Mock {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.script);
        }
    }

    fn mock() -> Mock {
        let unique = NEXT_SCRIPT.fetch_add(1, Ordering::SeqCst);
        let script = std::env::temp_dir().join(format!(
            "ww-launcher-mock-{}-{unique}.py",
            std::process::id()
        ));
        fs::write(&script, MOCK_SERVER).expect("写入 mock 服务脚本");
        let config = BackendConfig {
            program: "python3".to_string(),
            args: vec!["-u".to_string(), script.to_string_lossy().into_owned()],
            envs: Vec::new(),
        };
        let client = BackendClient::spawn(config).expect("启动 mock 服务");
        Mock { client, script }
    }

    fn assert_method(result: &Value, method: &str) {
        assert_eq!(result["method"], method);
    }

    #[test]
    fn all_command_methods_round_trip() {
        let mock = mock();
        let client = &mock.client;
        let game = Path::new("/tmp/ww-launcher-test-game");

        assert_method(&client.ping().unwrap(), "ping");

        let status = client.status(Some(game)).unwrap();
        assert_method(&status, "status");
        assert_eq!(status["params"]["game_path"], "/tmp/ww-launcher-test-game");
        assert_eq!(client.status(None).unwrap()["params"], json!({}));

        assert_eq!(client.config_list().unwrap()["params"], json!({}));
        assert_eq!(
            client.config_get("lang").unwrap()["params"],
            json!({"key": "lang"})
        );
        assert_eq!(
            client.config_set("lang", json!("en")).unwrap()["params"],
            json!({"key": "lang", "value": "en"})
        );
        assert_eq!(
            client.config_unset("lang").unwrap()["params"],
            json!({"key": "lang", "unset": true})
        );

        let sync = client.sync(game, true, false, true).unwrap();
        assert_method(&sync, "sync");
        assert_eq!(
            sync["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "force": true, "new": false, "recheck": true})
        );

        let download = client.download(game, "cn", "hd", true).unwrap();
        assert_method(&download, "download");
        assert_eq!(
            download["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "server": "cn", "tier": "hd", "force": true})
        );

        let resource_list = client.resource_list(game).unwrap();
        assert_method(&resource_list, "resource");
        assert_eq!(resource_list["params"]["action"], "list");
        assert_eq!(
            resource_list["params"]["game_path"],
            "/tmp/ww-launcher-test-game"
        );

        let resource_install = client
            .resource_install(
                game,
                "uhd",
                Some("https://example.invalid/index"),
                true,
                false,
            )
            .unwrap();
        assert_method(&resource_install, "resource");
        assert_eq!(
            resource_install["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "install",
                "tier": "uhd",
                "config_url": "https://example.invalid/index",
                "force_md5": true,
                "force": false
            })
        );

        let resource_remove = client.resource_remove(game, "sd", true).unwrap();
        assert_method(&resource_remove, "resource");
        assert_eq!(
            resource_remove["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "action": "remove", "tier": "sd", "confirmed": true})
        );

        let resource_use = client.resource_use(game, "hd").unwrap();
        assert_method(&resource_use, "resource");
        assert_eq!(
            resource_use["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game", "action": "use", "tier": "hd"})
        );

        let checkout = client
            .checkout(game, "bilibili", true, false, Some("hardlink"))
            .unwrap();
        assert_method(&checkout, "checkout");
        assert_eq!(
            checkout["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "server": "bilibili",
                "force_sync": true,
                "force": false,
                "cache_mode": "hardlink"
            })
        );
        let checkout_default = client.checkout(game, "cn", false, false, None).unwrap();
        assert!(checkout_default["params"].get("cache_mode").is_none());

        let predownload = client
            .predownload(
                game,
                "apply",
                true,
                Some("https://example.invalid/cfg"),
                true,
            )
            .unwrap();
        assert_method(&predownload, "predownload");
        assert_eq!(
            predownload["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "apply",
                "force": true,
                "confirmed": true,
                "config_url": "https://example.invalid/cfg"
            })
        );

        let incremental = client
            .incremental(game, "download", false, None, false)
            .unwrap();
        assert_method(&incremental, "incremental");
        assert_eq!(
            incremental["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "download",
                "force": false,
                "confirmed": false
            })
        );

        let clean_list = client.clean_list(game).unwrap();
        assert_method(&clean_list, "clean");
        assert_eq!(clean_list["params"]["action"], "list");

        let clean_delete = client
            .clean_delete(game, "cache:packages", true, Some("cn"))
            .unwrap();
        assert_method(&clean_delete, "clean");
        assert_eq!(
            clean_delete["params"],
            json!({
                "game_path": "/tmp/ww-launcher-test-game",
                "action": "delete",
                "key": "cache:packages",
                "confirmed": true,
                "confirm_server": "cn"
            })
        );

        assert_method(&client.update().unwrap(), "update");
        let log = client.log(game).unwrap();
        assert_method(&log, "log");
        assert_eq!(
            log["params"],
            json!({"game_path": "/tmp/ww-launcher-test-game"})
        );
    }

    #[test]
    fn events_are_decoded_from_download() {
        let mock = mock();
        let client = &mock.client;
        client.ping().unwrap();

        let events = client.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            BackendEvent::Ready { protocol: 1, version } if version == "9.9.9"
        )));

        client
            .download(Path::new("/tmp/ww-launcher-test-game"), "cn", "hd", false)
            .unwrap();
        let events = client.drain_events();
        assert!(events.iter().any(|event| matches!(
            event,
            BackendEvent::Log { request_id: Some(_), level, message }
                if level == "info" && message == "started"
        )));
        let progress: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                BackendEvent::Progress {
                    task_id,
                    kind,
                    label,
                    completed,
                    total,
                    speed,
                    state,
                    ..
                } => Some((
                    *task_id,
                    kind.as_deref(),
                    label.as_str(),
                    *completed,
                    *total,
                    *speed,
                    state.as_str(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            progress,
            vec![
                (
                    7,
                    Some("download"),
                    "pack",
                    1.5,
                    Some(3.0),
                    Some(2.0),
                    "updated"
                ),
                (
                    7,
                    Some("download"),
                    "pack",
                    3.0,
                    Some(3.0),
                    Some(2.0),
                    "removed"
                ),
            ]
        );
    }

    #[test]
    fn server_errors_are_returned_and_process_stays_alive() {
        let mock = mock();
        let client = &mock.client;
        let error = client.config_get("bad").unwrap_err();
        assert_eq!(
            error,
            BackendError::Server {
                code: "config_error".to_string(),
                message: "bad key".to_string(),
            }
        );
        assert_eq!(client.ping().unwrap()["method"], "ping");
    }

    #[test]
    fn spawn_failure_is_reported() {
        let config = BackendConfig {
            program: "/definitely/not/a/ww-manager".to_string(),
            args: Vec::new(),
            envs: Vec::new(),
        };
        assert!(matches!(
            BackendClient::spawn(config),
            Err(BackendError::Spawn(_))
        ));
    }

    #[test]
    fn real_backend_safe_command_smoke_when_configured() {
        let Ok(program) = std::env::var("WW_MANAGER_BIN") else {
            eprintln!("未设置 WW_MANAGER_BIN，跳过真实后端冒烟测试");
            return;
        };
        let unique = NEXT_SCRIPT.fetch_add(1, Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("ww-launcher-real-{}-{unique}", std::process::id()));
        let game = root.join("game");
        let config_home = root.join("config");
        fs::create_dir_all(&game).unwrap();
        fs::create_dir_all(&config_home).unwrap();
        let config = BackendConfig {
            program,
            args: Vec::new(),
            envs: vec![(
                "XDG_CONFIG_HOME".to_string(),
                config_home.to_string_lossy().into_owned(),
            )],
        };
        let client = BackendClient::spawn(config).expect("启动真实 ww-manager");

        let ping = client.ping().expect("ping");
        assert!(ping["protocol"].is_number());
        let status = client.status(Some(&game)).expect("status");
        assert_eq!(
            status["game_dir"],
            game.to_string_lossy().as_ref(),
            "status 返回游戏目录"
        );
        let config_list = client.config_list().expect("config list");
        assert!(config_list["items"].is_array());
        let lang = client.config_get("lang").expect("config get");
        assert_eq!(lang["items"][0]["key"], "lang");
        client.config_set("lang", json!("zh")).expect("config set");
        client.config_unset("lang").expect("config unset");

        assert!(client.resource_list(&game).expect("resource list")["tiers"].is_array());
        assert!(client.clean_list(&game).expect("clean list")["categories"].is_array());
        let log = client.log(&game).expect("log");
        assert!(log.get("found").is_some());

        let missing = game.join("missing");
        let sync_error = client.sync(&missing, false, false, false).unwrap_err();
        assert!(matches!(
            sync_error,
            BackendError::Server { ref code, .. } if code == "path_not_found"
        ));
        let download_error = client
            .download(&game, "bad-server", "hd", false)
            .unwrap_err();
        assert!(matches!(
            download_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let install_error = client
            .call("resource", json!({"action": "install", "game_path": game}))
            .unwrap_err();
        assert!(matches!(
            install_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let remove_error = client.resource_remove(&game, "hd", false).unwrap_err();
        assert!(matches!(
            remove_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let checkout_error = client
            .checkout(&game, "bad-server", false, false, None)
            .unwrap_err();
        assert!(matches!(
            checkout_error,
            BackendError::Server { ref code, .. } if code == "invalid_params"
        ));
        let predownload_error = client
            .predownload(&game, "apply", false, None, false)
            .unwrap_err();
        assert!(matches!(
            predownload_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let incremental_error = client
            .incremental(&game, "apply", false, None, false)
            .unwrap_err();
        assert!(matches!(
            incremental_error,
            BackendError::Server { ref code, .. } if code == "confirmation_required"
        ));
        let clean_error = client
            .clean_delete(&game, "no-such-target", true, None)
            .unwrap_err();
        assert!(matches!(
            clean_error,
            BackendError::Server { ref code, .. } if code == "not_found"
        ));

        drop(client);
        let _ = fs::remove_dir_all(&root);
    }
