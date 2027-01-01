use std::time::Duration;

use serde_json::{Map, Value, json};
use ww_launcher::kurobbs::api::{KuroClient, KuroError, fetch_daily_with_refresh, pick_wuwa_role};
use ww_launcher::kurobbs::config::{
    DailySnapshot, KurobbsConfig, config_path, load_config, load_snapshot, save_config,
    save_snapshot, snapshot_path, unix_now,
};
use ww_launcher::kurobbs::http::ReqwestTransport;
use ww_launcher::kurobbs::login::run_login_server;

use super::super::output::CliIo;
use super::super::types::{CliError, Global, KurobbsCmd};

const LOGIN_TIMEOUT_SECS: u64 = 180;
const HTTP_TIMEOUT_SECS: u64 = 20;

fn runtime(error: KuroError) -> CliError {
    CliError::runtime(error.to_string())
}

fn config_error(message: String) -> CliError {
    CliError::runtime(message)
}

pub(crate) fn execute_kurobbs(
    global: &Global,
    command: KurobbsCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let path = config_path(&global.settings_path());
    match command {
        KurobbsCmd::Login { token } => execute_login(&path, token, io),
        KurobbsCmd::Status => execute_status(&path),
        KurobbsCmd::Daily => execute_daily(&path),
    }
}

fn execute_login(
    path: &std::path::Path,
    token: Option<String>,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let (token, method) = match token {
        Some(token) => {
            let token = token.trim().to_string();
            if token.is_empty() {
                return Err(CliError::usage("--token 不能为空"));
            }
            (token, "token")
        }
        None => {
            let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
                .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
            let mut on_ready = |url: &str| {
                io.log("info", &format!("请在浏览器打开：{url}"));
            };
            let token = run_login_server(
                &transport,
                Duration::from_secs(LOGIN_TIMEOUT_SECS),
                &mut on_ready,
            )
            .map_err(CliError::runtime)?;
            (token, "web")
        }
    };
    let mut config = load_config(path).map_err(config_error)?.unwrap_or_default();
    config.token = token;
    config.clear_session();
    config.updated_at = unix_now();
    save_config(path, &config).map_err(config_error)?;
    Ok(json!({
        "logged_in": true,
        "method": method,
        "config_path": path.display().to_string(),
    }))
}

fn execute_status(path: &std::path::Path) -> Result<Value, CliError> {
    let config = load_config(path).map_err(config_error)?;
    let snapshot = load_snapshot(&snapshot_path()).map_err(config_error)?;
    let snapshot_value = match snapshot {
        Some(snapshot) => json!({
            "fetched_at": snapshot.fetched_at,
            "role_id": snapshot.role_id,
            "server_id": snapshot.server_id,
            "cache_path": snapshot_path().display().to_string(),
        }),
        None => Value::Null,
    };
    let value = match config {
        Some(config) => json!({
            "logged_in": config.has_token(),
            "config_path": path.display().to_string(),
            "has_b_at": !config.b_at.trim().is_empty(),
            "role_id": config.role_id,
            "role_name": config.role_name,
            "server_id": config.server_id,
            "updated_at": config.updated_at,
            "snapshot": snapshot_value,
        }),
        None => json!({
            "logged_in": false,
            "config_path": path.display().to_string(),
            "has_b_at": false,
            "role_id": "",
            "role_name": "",
            "server_id": "",
            "updated_at": 0,
            "snapshot": snapshot_value,
        }),
    };
    Ok(value)
}

fn execute_daily(path: &std::path::Path) -> Result<Value, CliError> {
    let mut config = load_config(path)
        .map_err(config_error)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| runtime(KuroError::NotLoggedIn))?;
    let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
    let client = KuroClient::new(&transport);
    if config.role_id.trim().is_empty() || config.server_id.trim().is_empty() {
        let roles = client.role_list(&config.token).map_err(runtime)?;
        let role = pick_wuwa_role(&roles).ok_or_else(|| runtime(KuroError::NoRole))?;
        config.role_id = role.role_id.clone();
        config.server_id = role.server_id.clone();
        config.role_name = role.role_name.clone();
    }
    let mut b_at = config.b_at.clone();
    let daily = fetch_daily_with_refresh(
        &client,
        &config.token,
        &mut b_at,
        &config.role_id,
        &config.server_id,
    )
    .map_err(runtime)?;
    config.b_at = b_at;
    config.updated_at = unix_now();
    save_config(path, &config).map_err(config_error)?;

    let fetched_at = unix_now();
    let cache_path = snapshot_path();
    let snapshot = DailySnapshot {
        fetched_at,
        role_id: config.role_id.clone(),
        server_id: config.server_id.clone(),
        data: daily.clone(),
    };
    save_snapshot(&cache_path, &snapshot).map_err(config_error)?;

    let mut value = match serde_json::to_value(&daily) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    value.insert("fetched_at".into(), json!(fetched_at));
    value.insert("cache_path".into(), json!(cache_path.display().to_string()));
    Ok(Value::Object(value))
}
