use std::time::Duration;

use serde_json::{Map, Value, json};
use ww_launcher::kurobbs::api::{
    KuroClient, KuroError, SignInResult, fetch_daily_with_refresh, find_wuwa_role, pick_wuwa_role,
};
use ww_launcher::kurobbs::config::{
    DailySnapshot, KurobbsConfig, SNAPSHOT_SCHEMA_VERSION, SyncState, config_path, load_config,
    load_sign_in_record, load_snapshot, local_date_string, local_month_string, save_config,
    save_sign_in_record, save_snapshot, save_sync_state, sign_in_path, signed_on, snapshot_dir,
    snapshot_path, sync_state_path, unix_now,
};
use ww_launcher::kurobbs::http::{ReqwestTransport, Transport};
use ww_launcher::kurobbs::login::run_login_server_with_settings;
use ww_launcher::kurobbs::sync::sync_snapshots;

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
        KurobbsCmd::Login { token } => execute_login(&path, &global.settings_path(), token, io),
        KurobbsCmd::Status => execute_status(&path),
        KurobbsCmd::Daily { role } => execute_daily(&path, role, io),
        KurobbsCmd::Sync { role } => execute_sync(&path, role, io),
        KurobbsCmd::Icons { prune, all } => execute_icons(&path, prune, all),
        KurobbsCmd::SignIn => execute_signin(&path, io),
    }
}

struct SelectedRole {
    role_id: String,
    server_id: String,
    role_name: String,
    role_count: Option<usize>,
}

fn ensure_account(
    client: &KuroClient<'_>,
    config: &mut KurobbsConfig,
    path: &std::path::Path,
    requested_role: Option<&str>,
) -> Result<SelectedRole, CliError> {
    let configured = match requested_role {
        Some(role_id) => config.role_id == role_id && !config.server_id.trim().is_empty(),
        None => !config.role_id.trim().is_empty() && !config.server_id.trim().is_empty(),
    };
    let mut role_count = None;
    if !configured {
        let roles = client.role_list(&config.token).map_err(runtime)?;
        role_count = Some(roles.len());
        let picked = match requested_role {
            Some(role_id) => find_wuwa_role(&roles, role_id)
                .cloned()
                .ok_or_else(|| runtime(KuroError::RoleNotFound(role_id.to_string())))?,
            None => pick_wuwa_role(&roles)
                .cloned()
                .ok_or_else(|| runtime(KuroError::NoRole))?,
        };
        config.select_role(&picked);
        config.updated_at = unix_now();
        save_config(path, config).map_err(config_error)?;
    }
    let account = config
        .selected_account()
        .ok_or_else(|| runtime(KuroError::NoRole))?;
    Ok(SelectedRole {
        role_id: account.role_id.to_string(),
        server_id: account.server_id.to_string(),
        role_name: account.role_name.to_string(),
        role_count,
    })
}

fn execute_login(
    path: &std::path::Path,
    settings_path: &std::path::Path,
    token: Option<String>,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
    login_with_transport(path, settings_path, token, io, &transport)
}

pub(crate) fn login_with_transport(
    path: &std::path::Path,
    settings_path: &std::path::Path,
    token: Option<String>,
    io: &CliIo<'_>,
    transport: &dyn Transport,
) -> Result<Value, CliError> {
    let (token, method) = match token {
        Some(token) => {
            let token = token.trim().to_string();
            if token.is_empty() {
                return Err(CliError::usage("--token 不能为空"));
            }
            KuroClient::new(transport)
                .role_list(&token)
                .map_err(runtime)?;
            (token, "token")
        }
        None => {
            let mut on_ready = |url: &str| {
                io.log("info", &format!("请在浏览器打开：{url}"));
            };
            let token = run_login_server_with_settings(
                transport,
                Duration::from_secs(LOGIN_TIMEOUT_SECS),
                settings_path,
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
    let snapshot_value = match config.as_ref().and_then(KurobbsConfig::selected_account) {
        Some(account) => {
            let cache_path = snapshot_path(account.role_id);
            match load_snapshot(&cache_path).map_err(config_error)? {
                Some(snapshot) => json!({
                    "fetched_at": snapshot.fetched_at,
                    "role_id": snapshot.role_id,
                    "server_id": snapshot.server_id,
                    "cache_path": cache_path.display().to_string(),
                }),
                None => Value::Null,
            }
        }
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

fn execute_daily(
    path: &std::path::Path,
    role: Option<String>,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let mut config = load_config(path)
        .map_err(config_error)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| runtime(KuroError::NotLoggedIn))?;
    let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
    let client = KuroClient::new(&transport);
    let requested_role = role.map(|value| value.trim().to_string());
    let selected = ensure_account(&client, &mut config, path, requested_role.as_deref())?;
    let selected_role = json!({
        "role_id": selected.role_id,
        "role_name": selected.role_name,
        "server_id": selected.server_id,
    });
    let message = match selected.role_count {
        Some(count) if count > 1 => format!(
            "账号下有 {count} 个鸣潮角色，使用 {}（role_id={}）",
            config.role_name, config.role_id
        ),
        _ => format!(
            "使用角色 {}（role_id={}）",
            config.role_name, config.role_id
        ),
    };
    io.log("info", &message);
    let role_id = selected.role_id;
    let server_id = selected.server_id;
    let mut b_at = config.b_at.clone();
    let daily = fetch_daily_with_refresh(&client, &config.token, &mut b_at, &role_id, &server_id)
        .map_err(runtime)?;
    config.b_at = b_at;
    config.updated_at = unix_now();
    save_config(path, &config).map_err(config_error)?;

    let fetched_at = unix_now();
    let cache_path = snapshot_path(&role_id);
    let snapshot = DailySnapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        fetched_at,
        role_id: role_id.clone(),
        server_id: server_id.clone(),
        data: daily.clone(),
    };
    save_snapshot(&cache_path, &snapshot).map_err(config_error)?;

    let mut value = match serde_json::to_value(&daily) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    value.insert("fetched_at".into(), json!(fetched_at));
    value.insert("schema_version".into(), json!(SNAPSHOT_SCHEMA_VERSION));
    value.insert("cache_path".into(), json!(cache_path.display().to_string()));
    value.insert("selected_role".into(), selected_role);
    Ok(Value::Object(value))
}

fn execute_signin(path: &std::path::Path, io: &CliIo<'_>) -> Result<Value, CliError> {
    let mut config = load_config(path)
        .map_err(config_error)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| runtime(KuroError::NotLoggedIn))?;
    let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
    let client = KuroClient::new(&transport);
    let selected = ensure_account(&client, &mut config, path, None)?;
    let now = unix_now();
    let today = local_date_string(now);
    let record_path = sign_in_path(&selected.role_id);
    let mut record = load_sign_in_record(&record_path)
        .map_err(config_error)?
        .unwrap_or_default();
    let cache_path = snapshot_path(&selected.role_id);
    if signed_on(&record, &today) {
        io.log("info", &format!("{} 今日已签到，跳过", selected.role_name));
        return Ok(json!({
            "signed": true,
            "skipped": true,
            "reason": "already_signed_today",
            "date": today,
            "role_id": selected.role_id,
            "cache_path": cache_path.display().to_string(),
        }));
    }
    let mut b_at = config.b_at.clone();
    let status = client
        .sign_in_status(
            &config.token,
            &mut b_at,
            &selected.role_id,
            &selected.server_id,
        )
        .and_then(|already| {
            if already {
                Ok(SignInResult::AlreadySigned)
            } else {
                let month = local_month_string(now);
                client.sign_in(
                    &config.token,
                    &mut b_at,
                    &selected.role_id,
                    &selected.server_id,
                    &month,
                )
            }
        });
    let status = match status {
        Ok(status) => status,
        Err(error) => {
            if b_at != config.b_at {
                config.b_at = b_at;
                config.updated_at = unix_now();
                let _ = save_config(path, &config);
            }
            record.last_attempt_at = now;
            record.last_error = Some(error.to_string());
            let _ = save_sign_in_record(&record_path, &record);
            return Err(runtime(error));
        }
    };
    record.last_sign_date = today.clone();
    record.last_attempt_at = now;
    record.last_error = None;
    save_sign_in_record(&record_path, &record).map_err(config_error)?;
    if b_at != config.b_at {
        config.b_at = b_at.clone();
        config.updated_at = unix_now();
        save_config(path, &config).map_err(config_error)?;
    }

    let mut b_at = config.b_at.clone();
    let mut snapshot_updated = false;
    let mut daily_error = None;
    match fetch_daily_with_refresh(
        &client,
        &config.token,
        &mut b_at,
        &selected.role_id,
        &selected.server_id,
    ) {
        Ok(daily) => {
            config.b_at = b_at;
            config.updated_at = unix_now();
            save_config(path, &config).map_err(config_error)?;
            let fetched_at = unix_now();
            let snapshot = DailySnapshot {
                schema_version: SNAPSHOT_SCHEMA_VERSION,
                fetched_at,
                role_id: selected.role_id.clone(),
                server_id: selected.server_id.clone(),
                data: daily,
            };
            save_snapshot(&cache_path, &snapshot).map_err(config_error)?;
            snapshot_updated = true;
        }
        Err(error) => {
            let message = format!("已签到但刷新每日数据失败：{error}");
            record.last_error = Some(message.clone());
            let _ = save_sign_in_record(&record_path, &record);
            daily_error = Some(message);
        }
    }
    let status_text = match status {
        SignInResult::Signed => "signed",
        SignInResult::AlreadySigned => "already_signed",
    };
    io.log(
        "info",
        &format!("{} 签到状态：{status_text}", selected.role_name),
    );
    let mut value = json!({
        "signed": true,
        "skipped": false,
        "status": status_text,
        "date": today,
        "role_id": selected.role_id,
        "cache_path": cache_path.display().to_string(),
        "snapshot_updated": snapshot_updated,
    });
    if let Some(error) = daily_error
        && let Some(object) = value.as_object_mut()
    {
        object.insert("daily_error".into(), json!(error));
    }
    Ok(value)
}

fn execute_sync(
    path: &std::path::Path,
    role: Option<String>,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    let transport = ReqwestTransport::new(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .map_err(|error| CliError::runtime(format!("无法初始化 HTTP 客户端：{error}")))?;
    execute_sync_with_transport(path, role, io, &transport)
}

pub(crate) fn execute_sync_with_transport(
    path: &std::path::Path,
    role: Option<String>,
    io: &CliIo<'_>,
    transport: &dyn Transport,
) -> Result<Value, CliError> {
    let mut config = load_config(path)
        .map_err(config_error)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| runtime(KuroError::NotLoggedIn))?;
    let client = KuroClient::new(transport);
    let requested_role = role.map(|value| value.trim().to_string());
    let selected = ensure_account(&client, &mut config, path, requested_role.as_deref())?;
    let selected_role = json!({
        "role_id": selected.role_id,
        "role_name": selected.role_name,
        "server_id": selected.server_id,
    });
    let message = match selected.role_count {
        Some(count) if count > 1 => format!(
            "账号下有 {count} 个鸣潮角色，使用 {}（role_id={}）",
            config.role_name, config.role_id
        ),
        _ => format!(
            "使用角色 {}（role_id={}）",
            config.role_name, config.role_id
        ),
    };
    io.log("info", &message);
    let role_id = selected.role_id;
    let server_id = selected.server_id;
    let mut b_at = config.b_at.clone();
    let out_dir = snapshot_dir(&role_id);
    let report = sync_snapshots(
        &client,
        &config.token,
        &mut b_at,
        &role_id,
        &server_id,
        &out_dir,
    )
    .map_err(runtime)?;
    config.b_at = b_at;
    config.updated_at = unix_now();
    save_config(path, &config).map_err(config_error)?;

    let icon_requests = crate::ui_assets::collect_account_icon_requests(&role_id);
    let icons = crate::ui_assets::sync_icons_now(&icon_requests);
    if let Some(error) = &icons.manifest_error {
        io.log("warning", &format!("图标缓存清单保存失败：{error}"));
    }

    let mut value = match serde_json::to_value(&report) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    value.insert("cache_dir".into(), json!(out_dir.display().to_string()));
    value.insert("selected_role".into(), selected_role);
    value.insert(
        "icons".into(),
        json!({
            "requested": icon_requests.len(),
            "downloaded": icons.ready.len(),
            "skipped": icons.skipped,
            "failed": icons.failed.len(),
            "missing": icons.missing.len(),
        }),
    );
    if !report.all_ok() {
        let failed = report.failed_names().join("、");
        return Err(CliError::runtime(format!("部分战绩快照抓取失败：{failed}")));
    }
    let state = SyncState {
        last_success_at: unix_now(),
    };
    if let Err(error) = save_sync_state(&sync_state_path(&role_id), &state) {
        io.log("warning", &format!("保存同步时间失败：{error}"));
    }
    Ok(Value::Object(value))
}

fn execute_icons(path: &std::path::Path, prune: bool, all: bool) -> Result<Value, CliError> {
    let cache = crate::ui_assets::cache_dir();
    let manifest = crate::ui_assets::manifest_path(&cache);
    if prune {
        let outcome = crate::ui_assets::prune_icons_now();
        if let Some(error) = outcome.manifest_error {
            return Err(CliError::runtime(error));
        }
        return Ok(json!({
            "cache_dir": cache.display().to_string(),
            "manifest": manifest.display().to_string(),
            "pruned": outcome.removed,
            "kept": outcome.kept,
        }));
    }
    if all {
        let role_id = match load_config(path) {
            Ok(Some(config)) => {
                let role_id = config.role_id.trim().to_string();
                (!role_id.is_empty()).then_some(role_id)
            }
            _ => None,
        };
        let outcome = crate::ui_assets::ensure_all_icons_for_role(role_id.as_deref());
        if let Some(error) = outcome.manifest_error {
            return Err(CliError::runtime(error));
        }
        return Ok(json!({
            "full": true,
            "role_id": role_id,
            "cache_dir": cache.display().to_string(),
            "manifest": manifest.display().to_string(),
            "downloaded": outcome.ready,
            "skipped": outcome.skipped,
            "failed": outcome.failed,
            "missing": outcome.missing,
        }));
    }
    let config = load_config(path)
        .map_err(config_error)?
        .filter(KurobbsConfig::has_token)
        .ok_or_else(|| runtime(KuroError::NotLoggedIn))?;
    let account = config.selected_account().ok_or_else(|| {
        CliError::runtime("尚未选择库街区角色，请先运行 kurobbs daily 或 kurobbs sync")
    })?;
    let role_id = account.role_id.to_string();
    let requests = crate::ui_assets::collect_account_icon_requests(&role_id);
    let outcome = crate::ui_assets::sync_icons_now(&requests);
    if let Some(error) = outcome.manifest_error {
        return Err(CliError::runtime(error));
    }
    Ok(json!({
        "role_id": role_id,
        "cache_dir": cache.display().to_string(),
        "manifest": manifest.display().to_string(),
        "requested": requests.len(),
        "downloaded": outcome.ready,
        "skipped": outcome.skipped,
        "failed": outcome.failed,
        "missing": outcome.missing,
    }))
}
