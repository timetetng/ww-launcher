mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use common::{TestEnv, assert_code, assert_runtime_error, assert_success};
use serde_json::Value;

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
