mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::{TestEnv, assert_code, assert_runtime_error, assert_success};
use serde_json::{Value, json};

#[test]
fn kurobbs_login_status_and_missing_token_daily() {
    let env = TestEnv::new("kurobbs");
    let token = "env-secret-token-123";

    let (value, output) = env.run_json(&["--json", "kurobbs", "status"]);
    assert_code(&output, 0);
    assert_success(&value, "kurobbs.status");
    assert_eq!(value["data"]["logged_in"], Value::Bool(false));

    let (value, output) = env.run_json(&["--json", "kurobbs", "login", "--token", token]);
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
fn kurobbs_status_reads_snapshot_of_selected_account() {
    let env = TestEnv::new("kurobbs-status-account");
    let token = "env-secret-token-456";
    let (value, output) = env.run_json(&["--json", "kurobbs", "login", "--token", token]);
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
