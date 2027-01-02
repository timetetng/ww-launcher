#![cfg(unix)]

mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::thread;

use common::{TestEnv, assert_code, assert_runtime_error, assert_success, parse_json};
use serde_json::{Value, json};

fn run_with_mock(env: &TestEnv, args: &[&str], body: String) -> (Value, std::process::Output) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0u8; 8192];
        let _ = stream.read(&mut buffer);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let mut command = env.command(args);
    command.env("WW_LAUNCHER_KUROBBS_BASE_URL", format!("http://{addr}"));
    let output = command.output().expect("run ww-launcher binary");
    server.join().unwrap();
    (parse_json(&output), output)
}

fn run_login_with_mock(
    env: &TestEnv,
    token: &str,
    body: &'static str,
) -> (Value, std::process::Output) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buffer = [0u8; 8192];
        let _ = stream.read(&mut buffer);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let mut command = env.command(&["--json", "kurobbs", "login", "--token", token]);
    command.env("WW_LAUNCHER_KUROBBS_BASE_URL", format!("http://{addr}"));
    let output = command.output().expect("run ww-launcher binary");
    server.join().unwrap();
    (parse_json(&output), output)
}

#[test]
fn kurobbs_login_status_and_missing_token_daily() {
    let env = TestEnv::new("kurobbs");
    let token = "env-secret-token-123";

    let (value, output) = env.run_json(&["--json", "kurobbs", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.status");
    assert_eq!(value["data"]["logged_in"], Value::Bool(false));

    let (value, output) =
        run_login_with_mock(&env, token, r#"{"code":0,"msg":"请求成功","data":[]}"#);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.login");
    assert_eq!(value["data"]["logged_in"], Value::Bool(true));
    assert!(!value.to_string().contains(token));
    assert!(!String::from_utf8_lossy(&output.stderr).contains(token));

    let file = env.config_dir.join("kurobbs.json");
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    let (value, output) = env.run_json(&["--json", "kurobbs", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.status");
    assert_eq!(value["data"]["logged_in"], Value::Bool(true));
    assert_eq!(
        value["data"]["config_path"],
        Value::String(file.display().to_string())
    );
    assert!(!value.to_string().contains(token));

    // 未登录时 daily 不访问网络，直接返回运行错误。
    let _ = fs::remove_file(&file);
    let (value, output) = env.run_json(&["--json", "kurobbs", "daily"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "kurobbs.daily");
    assert!(value["error"].as_str().unwrap().contains("尚未登录"));
}

#[test]
fn kurobbs_sync_failure_does_not_update_last_sync_state() {
    let env = TestEnv::new("kurobbs-sync-failure");
    let token = "env-secret-token-sync";
    let (value, output) =
        run_login_with_mock(&env, token, r#"{"code":0,"msg":"请求成功","data":[]}"#);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.login");

    let file = env.config_dir.join("kurobbs.json");
    let mut config: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    config["role_id"] = json!("100000002");
    config["server_id"] = json!("srv-a");
    config["role_name"] = json!("account-a");
    config["b_at"] = json!("old-bat");
    fs::write(&file, serde_json::to_string_pretty(&config).unwrap()).unwrap();

    let state_dir = env.home.join(".local/share/ww-launcher/kurobbs/100000002");
    fs::create_dir_all(&state_dir).unwrap();
    let state_path = state_dir.join("sync_state.json");
    fs::write(
        &state_path,
        json!({"last_success_at": 1700000000}).to_string(),
    )
    .unwrap();

    let error_body = json!({"code": 220, "msg": "登录已过期", "data": null}).to_string();
    let (value, output) = run_with_mock(&env, &["--json", "kurobbs", "sync"], error_body.clone());
    assert_code(&output, 1);
    assert_runtime_error(&value, "kurobbs.sync");
    let state: Value = serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
    assert_eq!(state["last_success_at"], json!(1700000000));

    fs::remove_file(&state_path).unwrap();
    let (value, output) = run_with_mock(&env, &["--json", "kurobbs", "sync"], error_body);
    assert_code(&output, 1);
    assert_runtime_error(&value, "kurobbs.sync");
    assert!(!state_path.exists());
}

#[test]
fn kurobbs_status_reads_snapshot_of_selected_account() {
    let env = TestEnv::new("kurobbs-status-account");
    let token = "env-secret-token-456";
    let (value, output) =
        run_login_with_mock(&env, token, r#"{"code":0,"msg":"请求成功","data":[]}"#);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.login");

    let file = env.config_dir.join("kurobbs.json");
    let mut config: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    config["role_id"] = json!("100000002");
    config["server_id"] = json!("srv-a");
    config["role_name"] = json!("account-a");
    fs::write(&file, serde_json::to_string_pretty(&config).unwrap()).unwrap();

    let data_root = env.home.join(".local/share/ww-launcher/kurobbs");
    let dir_a = data_root.join("100000002");
    let dir_b = data_root.join("100000003");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();
    fs::write(
        dir_a.join("daily.json"),
        json!({
            "fetched_at": 1700000001,
            "role_id": "100000002",
            "server_id": "srv-a",
            "data": {"roleId": "100000002", "roleName": "account-a"}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        dir_b.join("daily.json"),
        json!({
            "fetched_at": 1700000002,
            "role_id": "100000003",
            "server_id": "srv-b",
            "data": {"roleId": "100000003", "roleName": "account-b"}
        })
        .to_string(),
    )
    .unwrap();

    let (value, output) = env.run_json(&["--json", "kurobbs", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.status");
    assert_eq!(value["data"]["role_id"], json!("100000002"));
    assert_eq!(value["data"]["snapshot"]["role_id"], json!("100000002"));
    assert_eq!(value["data"]["snapshot"]["server_id"], json!("srv-a"));
    assert_eq!(value["data"]["snapshot"]["fetched_at"], json!(1700000001));
    let cache_path = value["data"]["snapshot"]["cache_path"].as_str().unwrap();
    assert!(cache_path.ends_with("kurobbs/100000002/daily.json"));
    assert!(!value.to_string().contains(token));
}

#[test]
fn kurobbs_icons_prune_removes_expired_entries_and_keeps_others() {
    let env = TestEnv::new("kurobbs-icons");
    let cache = env.home.join(".local/share/ww-launcher/cache/icons");
    fs::create_dir_all(&cache).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(cache.join("fresh.png"), b"fresh").unwrap();
    fs::write(cache.join("old.png"), b"old").unwrap();
    fs::write(cache.join("untracked.png"), b"keep").unwrap();
    fs::write(
        cache.join("manifest.json"),
        json!({
            "version": 2,
            "entries": {
                "fresh.png": {"url": "https://example.com/fresh.png", "size": 5, "fetched_at": now},
                "old.png": {"url": "https://example.com/old.png", "size": 3, "fetched_at": 1}
            },
            "failures": {}
        })
        .to_string(),
    )
    .unwrap();

    let (value, output) = env.run_json(&["--json", "kurobbs", "icons", "--prune"]);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.icons");
    assert_eq!(value["data"]["pruned"], json!(["old.png"]));
    assert_eq!(value["data"]["kept"], json!(1));
    assert!(cache.join("fresh.png").is_file());
    assert!(!cache.join("old.png").exists());
    assert!(cache.join("untracked.png").is_file());
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(cache.join("manifest.json")).unwrap()).unwrap();
    assert!(manifest["entries"].get("fresh.png").is_some());
    assert!(manifest["entries"].get("old.png").is_none());
}

#[test]
fn kurobbs_icons_without_login_is_runtime_error() {
    let env = TestEnv::new("kurobbs-icons-nologin");
    let (value, output) = env.run_json(&["--json", "kurobbs", "icons"]);
    assert_code(&output, 1);
    assert_runtime_error(&value, "kurobbs.icons");
    assert!(value["error"].as_str().unwrap().contains("尚未登录"));
}
