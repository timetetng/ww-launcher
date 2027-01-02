#![cfg(unix)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::api::{
    BASE_DATA_PATH, CHALLENGE_DETAIL_PATH, CODE_BAT_EXPIRED, CODE_TOKEN_EXPIRED, KuroClient,
    KuroError, MATRIX_DETAIL_PATH, MATRIX_INDEX_PATH, ROLE_DATA_PATH, ROLE_DETAIL_PATH,
    SIGN_IN_PATH, SIGN_IN_STATUS_PATH, SLASH_DETAIL_PATH, SLASH_INDEX_PATH, SignInResult,
    TOWER_DETAIL_PATH, TOWER_INDEX_PATH, fetch_daily_with_refresh, find_wuwa_role, parse_daily,
    pick_wuwa_role,
};
use super::battle::{
    parse_base_data, parse_challenge_details, parse_matrix_detail, parse_matrix_index,
    parse_role_data, parse_role_detail, parse_slash_detail, parse_slash_index, parse_tower_detail,
    parse_tower_index,
};
use super::config::{
    AUTO_SYNC_INTERVAL_SECS, AUTO_SYNC_THROTTLE_SECS, DailySnapshot, KurobbsConfig, SignInRecord,
    SyncState, auto_sync_allowed, config_path, load_config, load_sign_in_record, load_snapshot,
    load_sync_state, save_config, save_sign_in_record, save_snapshot, save_sync_state,
    sign_in_path_in, signed_on, snapshot_path, snapshot_path_in, sync_due, sync_state_path,
    sync_state_path_in,
};
use super::http::{HttpRequest, Transport, decode_form, encode_form};
use super::login::{
    LOGIN_CANCELLED, LoginSession, WallpaperAsset, apply_accounts, fetch_accounts,
    handle_login_http, handle_login_http_with_session, logout, masked_token, run_login_server,
    run_login_server_with_cancel, save_token, switch_account,
};
use super::model::{DailyData, GameRole};
use super::score::{
    EchoScore, EchoWeights, PanelScoreParams, PanelStats, StatProp, config_code, echo_grade,
    energy_factor, panel_grade, panel_score, ratio_grade, score_echo, select_weight,
    stat_raw_score, total_echo_grade, total_echo_score,
};
use super::sync::sync_snapshots;

const DAILY_FIXTURE: &str = include_str!("fixtures/daily.json");
const DAILY_REAL_FIXTURE: &str = include_str!("fixtures/daily_real.json");
const ROLE_LIST_FIXTURE: &str = include_str!("fixtures/role_list.json");

type Responder = Box<dyn Fn(&HttpRequest) -> Result<String, String> + Send + Sync>;

struct MockTransport {
    requests: Arc<Mutex<Vec<HttpRequest>>>,
    responder: Responder,
}

impl MockTransport {
    fn new<F>(responder: F) -> Self
    where
        F: Fn(&HttpRequest) -> Result<String, String> + Send + Sync + 'static,
    {
        Self {
            requests: Arc::new(Mutex::new(Vec::new())),
            responder: Box::new(responder),
        }
    }

    fn requests(&self) -> Vec<HttpRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Transport for MockTransport {
    fn post_form(&self, request: &HttpRequest) -> Result<String, String> {
        self.requests.lock().unwrap().push(request.clone());
        (self.responder)(request)
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ww-launcher-kurobbs-{tag}-{}-{}",
        std::process::id(),
        super::config::unix_now()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn sign_in_record_round_trip_and_same_day_check() {
    let dir = temp_dir("signin-record");
    let path = sign_in_path_in(&dir, "100000001");
    assert_eq!(load_sign_in_record(&path).unwrap(), None);
    let record = SignInRecord {
        last_sign_date: "2027-01-02".into(),
        last_attempt_at: 123,
        last_error: Some("temporary".into()),
    };
    save_sign_in_record(&path, &record).unwrap();
    let loaded = load_sign_in_record(&path).unwrap().unwrap();
    assert!(signed_on(&loaded, "2027-01-02"));
    assert!(!signed_on(&loaded, "2027-01-03"));
    assert_eq!(loaded.last_attempt_at, 123);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sign_in_endpoints_use_expected_headers_and_handle_codes() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static SIGN_CALLS: AtomicUsize = AtomicUsize::new(0);
    SIGN_CALLS.store(0, Ordering::SeqCst);
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/aki/roleBox/requestToken") {
            assert_eq!(header(request, "b-at"), Some(""));
            assert_eq!(header(request, "token"), Some("tok"));
            let form = form_map(&request.form);
            assert_eq!(form.get("roleId").map(String::as_str), Some("100000001"));
            assert_eq!(form.get("serverId").map(String::as_str), Some("srv"));
            return Ok(json!({"code": 0, "data": {"accessToken": "fresh-bat"}}).to_string());
        }
        if request.url.ends_with(SIGN_IN_STATUS_PATH) {
            assert_eq!(header(request, "b-at"), Some("fresh-bat"));
            assert_eq!(header(request, "token"), Some("tok"));
            assert_eq!(
                request
                    .headers
                    .iter()
                    .find(|(key, _)| key == "devcode")
                    .map(|(_, value)| value.as_str()),
                Some("")
            );
            assert_eq!(header(request, "version"), Some("4.0.0"));
            let form = form_map(&request.form);
            assert_eq!(form.get("gameId").map(String::as_str), Some("3"));
            assert_eq!(form.get("roleId").map(String::as_str), Some("100000001"));
            assert_eq!(form.get("serverId").map(String::as_str), Some("srv"));
            return Ok(json!({"code": 0, "data": {"isSigIn": false}}).to_string());
        }
        if request.url.ends_with(SIGN_IN_PATH) {
            let call = SIGN_CALLS.fetch_add(1, Ordering::SeqCst);
            if call == 0 {
                assert_eq!(header(request, "b-at"), Some("stale-bat"));
                return Ok(json!({"code": CODE_BAT_EXPIRED, "msg": "数据令牌已失效"}).to_string());
            }
            assert_eq!(header(request, "b-at"), Some("fresh-bat"));
            assert_eq!(header(request, "token"), Some("tok"));
            assert_eq!(
                request
                    .headers
                    .iter()
                    .find(|(key, _)| key == "devcode")
                    .map(|(_, value)| value.as_str()),
                Some("")
            );
            assert_eq!(header(request, "version"), Some("4.0.0"));
            let form = form_map(&request.form);
            assert_eq!(form.get("reqMonth").map(String::as_str), Some("01"));
            return Ok(json!({"code": 0, "data": {}}).to_string());
        }
        Err("unexpected url".into())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = String::new();
    assert!(
        !client
            .sign_in_status("tok", &mut b_at, "100000001", "srv")
            .unwrap()
    );
    assert_eq!(b_at, "fresh-bat");
    let mut b_at = "stale-bat".to_string();
    assert_eq!(
        client
            .sign_in("tok", &mut b_at, "100000001", "srv", "01")
            .unwrap(),
        SignInResult::Signed
    );
    assert_eq!(b_at, "fresh-bat");
    let duplicate = MockTransport::new(|request| {
        if request.url.ends_with(SIGN_IN_PATH) {
            let form = form_map(&request.form);
            assert_eq!(form.get("reqMonth").map(String::as_str), Some("02"));
            return Ok(json!({"code": 1511, "msg": "请勿重复签到"}).to_string());
        }
        Err("unexpected url".into())
    });
    let duplicate_client = KuroClient::new(&duplicate);
    let mut b_at = "bat".to_string();
    assert_eq!(
        duplicate_client
            .sign_in("tok", &mut b_at, "100000001", "srv", "02")
            .unwrap(),
        SignInResult::AlreadySigned
    );
}

#[test]
fn config_round_trip_uses_0600_and_keeps_token_out_of_status() {
    let dir = temp_dir("config");
    let settings = dir.join("settings.json");
    let path = config_path(&settings);
    assert_eq!(path, dir.join("kurobbs.json"));

    // 预先创建宽松权限文件，保存后应收紧为 0600。
    fs::write(&path, "{}").unwrap();
    let mut perms = fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o644);
    fs::set_permissions(&path, perms).unwrap();

    let config = KurobbsConfig {
        token: "secret-token-value".into(),
        b_at: "bat-value".into(),
        role_id: "100000001".into(),
        server_id: "srv".into(),
        role_name: "漂泊者".into(),
        updated_at: 123,
    };
    save_config(&path, &config).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    let loaded = load_config(&path).unwrap().unwrap();
    assert_eq!(loaded.token, "secret-token-value");
    assert_eq!(loaded.b_at, "bat-value");
    assert_eq!(loaded.role_id, "100000001");
    assert!(loaded.has_token());

    // 配置文件的原始内容包含 token，但错误信息不应回显内容。
    fs::write(&path, "not-json-secret").unwrap();
    let error = load_config(&path).unwrap_err();
    assert!(!error.contains("secret"));
    assert!(error.contains("格式错误"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_selected_account_requires_role_and_server() {
    let mut config = KurobbsConfig::default();
    assert!(config.selected_account().is_none());
    config.role_id = "100000002".into();
    assert!(config.selected_account().is_none());
    config.server_id = "srv-a".into();
    config.role_name = "account-a".into();
    let account = config.selected_account().unwrap();
    assert_eq!(account.role_id, "100000002");
    assert_eq!(account.server_id, "srv-a");
    assert_eq!(account.role_name, "account-a");
    let role = GameRole {
        game_id: 3,
        role_id: "100000003".into(),
        server_id: "srv-b".into(),
        role_name: "account-b".into(),
        ..Default::default()
    };
    config.select_role(&role);
    assert_eq!(config.role_id, "100000003");
    assert_eq!(config.server_id, "srv-b");
    assert_eq!(config.role_name, "account-b");
}

#[test]
fn snapshot_path_and_cache_are_isolated_per_account() {
    let first = snapshot_path("100000002");
    let second = snapshot_path("100000003");
    assert_ne!(first, second);
    assert!(first.ends_with("ww-launcher/kurobbs/100000002/daily.json"));
    assert!(second.ends_with("ww-launcher/kurobbs/100000003/daily.json"));

    let dir = temp_dir("snapshot-accounts");
    let path_a = snapshot_path_in(&dir, "100000002");
    let path_b = snapshot_path_in(&dir, "100000003");
    let snapshot_a = DailySnapshot {
        schema_version: super::config::SNAPSHOT_SCHEMA_VERSION,
        fetched_at: 100,
        role_id: "100000002".into(),
        server_id: "srv-a".into(),
        data: DailyData::from_fixture(),
    };
    let snapshot_b = DailySnapshot {
        schema_version: super::config::SNAPSHOT_SCHEMA_VERSION,
        fetched_at: 200,
        role_id: "100000003".into(),
        server_id: "srv-b".into(),
        data: DailyData::from_fixture(),
    };
    save_snapshot(&path_a, &snapshot_a).unwrap();
    save_snapshot(&path_b, &snapshot_b).unwrap();
    let loaded_a = load_snapshot(&path_a).unwrap().unwrap();
    let loaded_b = load_snapshot(&path_b).unwrap().unwrap();
    assert_eq!(loaded_a.role_id, "100000002");
    assert_eq!(loaded_a.fetched_at, 100);
    assert_eq!(loaded_b.role_id, "100000003");
    assert_eq!(loaded_b.fetched_at, 200);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_state_is_stored_per_account() {
    let dir = temp_dir("sync-state");
    let path_a = sync_state_path_in(&dir, "100000002");
    let path_b = sync_state_path_in(&dir, "100000003");
    assert!(path_a.ends_with("ww-launcher/kurobbs/100000002/sync_state.json"));
    assert_ne!(path_a, path_b);
    assert_eq!(load_sync_state(&path_a).unwrap(), None);
    save_sync_state(
        &path_a,
        &SyncState {
            last_success_at: 111,
        },
    )
    .unwrap();
    save_sync_state(
        &path_b,
        &SyncState {
            last_success_at: 222,
        },
    )
    .unwrap();
    assert_eq!(
        load_sync_state(&path_a).unwrap().unwrap().last_success_at,
        111
    );
    assert_eq!(
        load_sync_state(&path_b).unwrap().unwrap().last_success_at,
        222
    );
    assert!(
        sync_state_path("100000002").ends_with("ww-launcher/kurobbs/100000002/sync_state.json")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn auto_sync_threshold_is_one_hour() {
    assert!(sync_due(10_000, None));
    assert!(sync_due(10_000, Some(0)));
    assert!(!sync_due(
        10_000,
        Some(10_000 - AUTO_SYNC_INTERVAL_SECS + 1)
    ));
    assert!(sync_due(10_000, Some(10_000 - AUTO_SYNC_INTERVAL_SECS)));
    assert!(sync_due(10_000, Some(10_001)));
}

#[test]
fn auto_sync_skips_when_in_flight_or_within_throttle() {
    let now = 10_000;
    let stale = Some(now - AUTO_SYNC_INTERVAL_SECS);
    let throttle = Duration::from_secs(AUTO_SYNC_THROTTLE_SECS);
    assert!(!auto_sync_allowed(now, stale, true, None));
    assert!(!auto_sync_allowed(
        now,
        stale,
        false,
        Some(throttle - Duration::from_secs(1))
    ));
    assert!(auto_sync_allowed(now, stale, false, Some(throttle)));
    assert!(auto_sync_allowed(now, stale, false, None));
    assert!(!auto_sync_allowed(now, Some(now), false, None));
}

#[test]
fn snapshot_round_trip_with_timestamp() {
    let dir = temp_dir("snapshot");
    let path = dir.join("daily.json");
    let data: DailyData = parse_daily(&serde_json::from_str(DAILY_FIXTURE).unwrap()).unwrap();
    let snapshot = DailySnapshot {
        schema_version: super::config::SNAPSHOT_SCHEMA_VERSION,
        fetched_at: 1700000000,
        role_id: "100000001".into(),
        server_id: "srv".into(),
        data,
    };
    save_snapshot(&path, &snapshot).unwrap();
    let loaded = load_snapshot(&path).unwrap().unwrap();
    assert_eq!(loaded.fetched_at, 1700000000);
    assert_eq!(loaded.role_id, "100000001");
    assert_eq!(loaded.data.role_name, "漂泊者");
    assert_eq!(loaded.data.energy_data.cur, 120);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sync_snapshots_writes_all_resources_with_schema_version_and_codes() {
    let dir = temp_dir("sync");
    let out_dir = dir.join("100000001");
    let transport = MockTransport::new(|request| {
        let path = request.url.trim_start_matches("https://api.kurobbs.com");
        let (code, data) = match path {
            super::api::DAILY_PATH => (0, json_fixture()),
            ROLE_DATA_PATH => (200, fixture_value("role_data.json")),
            TOWER_DETAIL_PATH => (200, fixture_value("tower.json")),
            SLASH_DETAIL_PATH => (200, fixture_value("slash.json")),
            MATRIX_DETAIL_PATH => (200, fixture_value("matrix.json")),
            other => panic!("unexpected path {other}"),
        };
        Ok(json!({"code": code, "msg": "ok", "data": data}).to_string())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = "bat-value".to_string();
    let report = sync_snapshots(&client, "tok", &mut b_at, "100000001", "srv", &out_dir).unwrap();
    assert!(report.all_ok());
    assert_eq!(
        report.schema_version,
        super::config::SNAPSHOT_SCHEMA_VERSION
    );
    let names: Vec<&str> = report
        .resources
        .iter()
        .map(|resource| resource.name.as_str())
        .collect();
    assert_eq!(names, vec!["daily", "tower", "slash", "matrix", "role"]);
    assert_eq!(report.resources[0].code, Some(0));
    assert_eq!(report.resources[1].code, Some(200));
    for resource in &report.resources {
        assert!(resource.ok, "{}", resource.name);
        assert!(resource.bytes.unwrap() > 0);
        let value: Value =
            serde_json::from_str(&fs::read_to_string(&resource.path).unwrap()).unwrap();
        assert_eq!(
            value["schema_version"],
            json!(super::config::SNAPSHOT_SCHEMA_VERSION)
        );
        assert!(value["fetched_at"].as_i64().unwrap() > 0);
        assert_eq!(value["role_id"], json!("100000001"));
    }
    let tower: Value =
        serde_json::from_str(&fs::read_to_string(out_dir.join("tower.json")).unwrap()).unwrap();
    let list = tower["data"]["difficultyList"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0]["difficultyName"], json!("稳定区"));
    assert_eq!(list[1]["difficultyName"], json!("深境区"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn daily_response_parses_all_models() {
    let data = DailyData::from_fixture();
    assert_eq!(data.game_id, 3);
    assert_eq!(data.user_id, 100001);
    assert_eq!(data.role_id, "100000001");
    assert_eq!(data.role_name, "漂泊者");
    assert!(data.has_sign_in);
    assert_eq!(data.sign_in_txt, "已签到");
    assert_eq!(data.energy_data.name, "结晶波片");
    assert_eq!(data.energy_data.cur, 120);
    assert_eq!(data.energy_data.total, 240);
    assert_eq!(data.energy_data.refresh_time_stamp, 1767225600);
    assert_eq!(data.liveness_data.cur, 60);
    assert_eq!(data.battle_pass_data.len(), 1);
    assert_eq!(data.battle_pass_data[0].name, "先约电台");
    let store = data.store_energy_data.as_ref().unwrap();
    assert_eq!(store.cur, 3);
    assert_eq!(store.total, 6);
    assert_eq!(store.time_pre_desc.as_deref(), Some("2天后刷新"));
    let tower = data.tower_data.as_ref().unwrap();
    assert_eq!(tower.cur, 24);
    assert_eq!(tower.total, 30);
    assert_eq!(tower.expire_time_stamp, Some(1768000000));
    assert_eq!(data.slash_tower_data.as_ref().unwrap().cur, 9000);
    assert_eq!(data.weekly_data.as_ref().unwrap().cur, 2);
    assert_eq!(data.weekly_rouge_data.as_ref().unwrap().total, Some(1));
    assert_eq!(data.weekly_frame_data.as_ref().unwrap().cur, 5);
    assert_eq!(data.server_time, 0);
    assert_eq!(data.server_name, "");
    assert!(data.sign_in_url.is_none());
    assert!(data.download_url.is_none());
    assert!(data.new_tower_data.is_none());
    assert!(data.activity_data.is_none());
}

#[test]
fn daily_real_response_parses_new_widgets() {
    let raw: Value = serde_json::from_str(DAILY_REAL_FIXTURE).unwrap();
    let data = parse_daily(&raw["data"]).unwrap();
    assert_eq!(data.game_id, 3);
    assert_eq!(data.user_id, 0);
    assert_eq!(data.role_id, "100000002");
    assert_eq!(data.server_time, 1798824321);
    assert!(!data.server_name.is_empty());
    assert!(data.sign_in_url.is_none());
    assert_eq!(
        data.download_url.as_deref(),
        Some("https://example.invalid/main")
    );
    assert_eq!(data.battle_pass_data.len(), 2);
    assert_eq!(data.battle_pass_data[0].cur, 19);
    assert_eq!(data.battle_pass_data[1].cur, 7800);
    assert_eq!(data.battle_pass_data[1].total, 12000);
    let new_tower = data.new_tower_data.as_ref().unwrap();
    assert_eq!(new_tower.cur, 61961);
    assert_eq!(new_tower.total, 0);
    assert_eq!(new_tower.refresh_time_stamp, 1801512000);
    let activity = data.activity_data.as_ref().unwrap();
    assert!(activity.enabled);
    assert_eq!(activity.end_time, 1799891999);
    assert_eq!(activity.core_rewards.len(), 5);
    assert_eq!(activity.core_rewards[0].status, Some(1));
    assert_eq!(activity.core_rewards[1].status, Some(0));
}

trait FixtureExt {
    fn from_fixture() -> DailyData;
}

impl FixtureExt for DailyData {
    fn from_fixture() -> DailyData {
        parse_daily(&serde_json::from_str(DAILY_FIXTURE).unwrap()).unwrap()
    }
}

#[test]
fn token_expired_code_220_maps_to_relogin() {
    let transport = MockTransport::new(|_| {
        Ok(
            json!({"code": CODE_TOKEN_EXPIRED, "msg": "登录已过期，请重新登录", "data": null})
                .to_string(),
        )
    });
    let client = KuroClient::new(&transport);
    let error = client
        .fetch_daily_raw("tok", "bat", "role", "srv")
        .unwrap_err();
    assert_eq!(error, KuroError::TokenExpired);
    assert!(error.to_string().contains("kurobbs login"));
}

#[test]
fn bat_expired_code_10903_refreshes_and_retries() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/aki/roleBox/requestToken") {
            let form = form_map(&request.form);
            assert_eq!(form.get("roleId").map(String::as_str), Some("100000001"));
            assert_eq!(form.get("serverId").map(String::as_str), Some("srv"));
            assert_eq!(header(&request, "token"), Some("tok"));
            return Ok(json!({"code": 0, "data": {"accessToken": "new-bat"}}).to_string());
        }
        if request.url.ends_with("/gamer/widget/game3/getData") {
            let form = form_map(&request.form);
            assert_eq!(form.get("type").map(String::as_str), Some("2"));
            assert_eq!(form.get("sizeType").map(String::as_str), Some("1"));
            assert_eq!(form.get("gameId").map(String::as_str), Some("3"));
            assert_eq!(header(request, "b-at"), Some("new-bat"));
            return Ok(json!({"code": 0, "data": json_fixture()}).to_string());
        }
        Err("unexpected url".into())
    });
    let client = KuroClient::new(&transport);
    // 首次 b-at 为空时直接派生，然后成功。
    let mut b_at = String::new();
    let daily = fetch_daily_with_refresh(&client, "tok", &mut b_at, "100000001", "srv").unwrap();
    assert_eq!(b_at, "new-bat");
    assert_eq!(daily.energy_data.cur, 120);
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    let daily_req = requests
        .iter()
        .find(|r| r.url.ends_with("/getData"))
        .unwrap();
    assert_eq!(header(daily_req, "source"), Some("ios"));
    assert_eq!(header(daily_req, "token"), Some("tok"));
    assert!(header(daily_req, "devCode").is_some());
    assert!(
        header(daily_req, "User-Agent")
            .unwrap()
            .contains("KuroGameBox")
    );
}

#[test]
fn bat_expired_on_existing_b_at_refreshes_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    CALLS.store(0, Ordering::SeqCst);
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/aki/roleBox/requestToken") {
            return Ok(json!({"code": 0, "data": {"accessToken": "fresh-bat"}}).to_string());
        }
        let call = CALLS.fetch_add(1, Ordering::SeqCst);
        if call == 0 {
            assert_eq!(header(request, "b-at"), Some("stale-bat"));
            return Ok(
                json!({"code": CODE_BAT_EXPIRED, "msg": "数据令牌已失效", "data": null})
                    .to_string(),
            );
        }
        assert_eq!(header(request, "b-at"), Some("fresh-bat"));
        Ok(json!({"code": 0, "data": json_fixture()}).to_string())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = "stale-bat".to_string();
    let daily = fetch_daily_with_refresh(&client, "tok", &mut b_at, "100000001", "srv").unwrap();
    assert_eq!(b_at, "fresh-bat");
    assert_eq!(daily.role_id, "100000001");
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}

#[test]
fn geetest_trigger_is_reported_not_automated() {
    let transport = MockTransport::new(|_| {
        Ok(json!({"code": 0, "msg": "请求成功", "data": {"geeTest": true}}).to_string())
    });
    let client = KuroClient::new(&transport);
    let error = client
        .fetch_daily_raw("tok", "bat", "role", "srv")
        .unwrap_err();
    assert_eq!(error, KuroError::CaptchaRequired);
    assert!(error.to_string().contains("极验"));
}

#[test]
fn role_list_filters_wuwa_roles() {
    let transport = MockTransport::new(|request| {
        assert!(request.url.ends_with("/gamer/role/list"));
        Ok(json!({
            "code": 0,
            "data": [
                {"gameId": 2, "roleId": "1", "roleName": "战双", "serverId": "pgr"},
                {"gameId": 3, "roleId": "100000001", "roleName": "漂泊者", "serverId": "srv"}
            ]
        })
        .to_string())
    });
    let client = KuroClient::new(&transport);
    let roles = client.role_list("tok").unwrap();
    assert_eq!(roles.len(), 1);
    let picked = pick_wuwa_role(&roles).unwrap();
    assert_eq!(picked.role_id, "100000001");
    assert_eq!(picked.server_id, "srv");
}

#[test]
fn role_list_parses_string_user_id_and_prefers_default_role() {
    let transport = MockTransport::new(|_| Ok(ROLE_LIST_FIXTURE.to_string()));
    let client = KuroClient::new(&transport);
    let roles = client.role_list("tok").unwrap();
    assert_eq!(roles.len(), 2);
    assert_eq!(roles[0].user_id, "200000001");
    assert!(roles[0].is_default);
    assert!(!roles[1].is_default);

    let picked = pick_wuwa_role(&roles).unwrap();
    assert_eq!(picked.role_id, "100000002");
    let selected = find_wuwa_role(&roles, "100000003").unwrap();
    assert_eq!(selected.role_id, "100000003");
    assert!(find_wuwa_role(&roles, "999999999").is_none());
}

#[test]
fn pick_wuwa_role_falls_back_when_no_default_flag() {
    let roles = vec![
        GameRole {
            game_id: 3,
            role_id: "100000001".into(),
            server_id: "srv".into(),
            ..Default::default()
        },
        GameRole {
            game_id: 3,
            role_id: "100000002".into(),
            server_id: "srv".into(),
            ..Default::default()
        },
    ];
    let picked = pick_wuwa_role(&roles).unwrap();
    assert_eq!(picked.role_id, "100000001");
}

#[test]
fn game_role_user_id_accepts_string_and_number() {
    let from_string: GameRole =
        serde_json::from_str(r#"{"gameId":3,"userId":"200000001","roleId":"1"}"#).unwrap();
    let from_number: GameRole =
        serde_json::from_str(r#"{"gameId":3,"userId":200000001,"roleId":"1"}"#).unwrap();
    assert_eq!(from_string.user_id, "200000001");
    assert_eq!(from_number.user_id, "200000001");
}

#[test]
fn role_list_parse_failure_keeps_detail() {
    let transport = MockTransport::new(|_| {
        Ok(json!({
            "code": 0,
            "data": [
                {"gameId": 3, "userId": "200000001", "roleId": 12345, "serverId": "srv"}
            ]
        })
        .to_string())
    });
    let client = KuroClient::new(&transport);
    let error = client.role_list("tok").unwrap_err();
    assert!(matches!(error, KuroError::Parse(_)));
    let message = error.to_string();
    assert!(message.contains("角色列表第 1 项"));
    assert!(message.contains("invalid type"));
}

#[test]
fn login_callback_uses_app_endpoint_and_validates_token() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/user/getSmsCodeForH5") {
            return Ok(json!({"code": 0, "data": {"geeTest": false}}).to_string());
        }
        if request.url.ends_with("/user/sdkLogin") {
            return Ok(json!({
                "code": 200,
                "msg": "请求成功",
                "data": {"token": "app-login-token", "userId": "1"}
            })
            .to_string());
        }
        if request.url.ends_with("/gamer/role/list") {
            return Ok(ROLE_LIST_FIXTURE.to_string());
        }
        Err("unexpected url".into())
    });

    let (response, token) = handle_login_http(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
    );
    assert_eq!(response.status, 200);
    assert!(token.is_none());
    assert!(response.body.contains("\"ok\":true"));

    let (response, token) = handle_login_http(
        "POST",
        "/login",
        "mobile=13800138000&code=123456",
        &transport,
    );
    assert_eq!(response.status, 200);
    assert_eq!(token.as_deref(), Some("app-login-token"));
    let requests = transport.requests();
    let login = requests
        .iter()
        .find(|r| r.url.ends_with("/user/sdkLogin"))
        .unwrap();
    assert!(!requests.iter().any(|r| r.url.ends_with("/sdkLoginForH5")));
    assert_eq!(header(login, "source"), Some("android"));
    assert_eq!(
        header(login, "devcode"),
        Some("2fba3859fe9bfe9099f2696b8648c2c6")
    );
    assert_eq!(header(login, "User-Agent"), Some("okhttp/3.10.0"));
    let form = form_map(&login.form);
    assert_eq!(form.get("mobile").map(String::as_str), Some("13800138000"));
    assert_eq!(form.get("code").map(String::as_str), Some("123456"));
    assert_eq!(
        form.get("devCode").map(String::as_str),
        Some("2fba3859fe9bfe9099f2696b8648c2c6")
    );
    assert_eq!(form.get("gameList").map(String::as_str), Some(""));
    assert!(requests.iter().any(|r| r.url.ends_with("/gamer/role/list")));

    let (response, token) = handle_login_http("POST", "/token", "token=manual%2Dtoken", &transport);
    assert_eq!(response.status, 200);
    assert_eq!(token.as_deref(), Some("manual-token"));
}

#[test]
fn login_accepts_string_encoded_data_and_rejects_role_list_token_errors() {
    let encoded = json!({"token": "string-data-token", "userId": "1"}).to_string();
    let transport = MockTransport::new(move |request| {
        if request.url.ends_with("/user/sdkLogin") {
            return Ok(json!({"code": 200, "msg": "请求成功", "data": encoded}).to_string());
        }
        if request.url.ends_with("/gamer/role/list") {
            return Ok(ROLE_LIST_FIXTURE.to_string());
        }
        Err("unexpected url".into())
    });
    let (response, token) = handle_login_http(
        "POST",
        "/login",
        "mobile=13800138000&code=123456",
        &transport,
    );
    assert!(response.body.contains("\"ok\":true"));
    assert_eq!(token.as_deref(), Some("string-data-token"));

    let rejected = MockTransport::new(|request| {
        if request.url.ends_with("/user/sdkLogin") {
            return Ok(json!({"code": 200, "data": {"token": "web-token"}}).to_string());
        }
        if request.url.ends_with("/gamer/role/list") {
            return Ok(json!({"code": 220, "msg": "登录已过期，请重新登录"}).to_string());
        }
        Err("unexpected url".into())
    });
    let (response, token) = handle_login_http(
        "POST",
        "/login",
        "mobile=13800138000&code=123456",
        &rejected,
    );
    assert!(token.is_none());
    assert!(response.body.contains("\"ok\":false"));
    assert!(response.body.contains("登录成功但 token 不可用"));
    assert!(response.body.contains("库街区登录已过期"));

    let (response, token) = handle_login_http("POST", "/token", "token=web-token", &rejected);
    assert!(token.is_none());
    assert!(response.body.contains("\"ok\":false"));
    assert!(response.body.contains("token 校验失败"));
    assert!(response.body.contains("库街区登录已过期"));
}

#[test]
fn login_page_renders_theme_and_wallpaper_route() {
    let theme = crate::theme::fallback_theme();
    let transport = MockTransport::new(|_| Ok("{}".into()));
    let mut session = LoginSession::with_parts(
        &theme,
        Some(WallpaperAsset {
            content_type: "image/jpeg",
            bytes: vec![1, 2, 3, 4],
        }),
        Duration::from_secs(60),
    );
    let (page, token) = handle_login_http_with_session("GET", "/", "", &transport, &mut session);
    assert!(token.is_none());
    assert_eq!(page.status, 200);
    assert!(page.body.contains("#06131f"));
    assert!(page.body.contains("#91ddd6"));
    assert!(page.body.contains("#e7cb97"));
    assert!(page.body.contains("viewport"));
    assert!(page.body.contains("font-serif"));
    assert!(page.body.contains("url('/wallpaper')"));
    assert!(page.body.contains("has-wallpaper"));
    assert!(page.body.contains("COOLDOWN_SECS = 60"));
    assert!(page.body.contains(" 秒后重试"));
    assert!(page.body.contains("登录成功"));
    assert!(!page.body.contains("__INK__"));

    let (wall, _) =
        handle_login_http_with_session("GET", "/wallpaper", "", &transport, &mut session);
    assert_eq!(wall.status, 200);
    assert_eq!(wall.content_type, "image/jpeg");
    let bytes = wall.to_bytes();
    assert!(bytes.windows(4).any(|window| window == [1, 2, 3, 4]));

    let mut fallback = LoginSession::with_parts(&theme, None, Duration::from_secs(60));
    let (missing, _) =
        handle_login_http_with_session("GET", "/wallpaper", "", &transport, &mut fallback);
    assert_eq!(missing.status, 404);
    let (page, _) = handle_login_http_with_session("GET", "/", "", &transport, &mut fallback);
    assert!(!page.body.contains("url('/wallpaper')"));
}

#[test]
fn login_session_reads_explicit_settings_path() {
    let dir = temp_dir("login-settings-path");
    let settings = dir.join("settings.json");
    fs::write(
        &settings,
        r##"{"theme_mode":"custom","theme_color":"#FF0000","wallpaper":null}"##,
    )
    .unwrap();
    let mut session = LoginSession::from_settings_path(&settings);
    let transport = MockTransport::new(|_| Ok("{}".into()));
    let (page, _) = handle_login_http_with_session("GET", "/", "", &transport, &mut session);
    assert!(page.body.contains("#ff0000"));
    assert!(!page.body.contains("url('/wallpaper')"));
    assert!(page.body.contains("startCooldown(res.cooldown)"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn login_send_enforces_server_cooldown_and_expires() {
    let transport =
        MockTransport::new(|_| Ok(json!({"code": 0, "data": {"geeTest": false}}).to_string()));
    let theme = crate::theme::fallback_theme();
    let mut session = LoginSession::with_parts(&theme, None, Duration::from_secs(60));
    let (first, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut session,
    );
    assert!(first.body.contains("\"ok\":true"));
    assert!(first.body.contains("\"cooldown\":60"));
    let (second, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut session,
    );
    assert!(second.body.contains("\"ok\":false"));
    assert!(second.body.contains("秒后再试"));
    assert!(second.body.contains("\"cooldown\""));
    assert_eq!(transport.requests().len(), 1);

    let mut short = LoginSession::with_parts(&theme, None, Duration::from_millis(20));
    let (first, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut short,
    );
    assert!(first.body.contains("\"ok\":true"));
    std::thread::sleep(Duration::from_millis(40));
    let (second, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut short,
    );
    assert!(second.body.contains("\"ok\":true"));
    assert_eq!(transport.requests().len(), 3);
}

#[test]
fn login_send_and_login_errors_return_visible_messages() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/user/getSmsCodeForH5") {
            return Ok(json!({"code": -1, "msg": "短信服务繁忙"}).to_string());
        }
        Ok(json!({"code": -1, "msg": "验证码错误"}).to_string())
    });
    let theme = crate::theme::fallback_theme();
    let mut session = LoginSession::with_parts(&theme, None, Duration::from_secs(60));
    let (invalid, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=1380013800&geeTestData=",
        &transport,
        &mut session,
    );
    assert!(invalid.body.contains("\"ok\":false"));
    assert!(invalid.body.contains("11 位手机号"));
    assert_eq!(transport.requests().len(), 0);

    let (failed, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut session,
    );
    assert!(failed.body.contains("\"ok\":false"));
    assert!(failed.body.contains("短信服务繁忙"));
    assert_eq!(transport.requests().len(), 1);
    let (retry, _) = handle_login_http_with_session(
        "POST",
        "/send",
        "mobile=13800138000&geeTestData=",
        &transport,
        &mut session,
    );
    assert!(retry.body.contains("\"ok\":false"));
    assert_eq!(transport.requests().len(), 2);

    let (login, token) = handle_login_http_with_session(
        "POST",
        "/login",
        "mobile=13800138000&code=123456",
        &transport,
        &mut session,
    );
    assert!(token.is_none());
    assert!(login.body.contains("\"ok\":false"));
    assert!(login.body.contains("验证码错误"));
}

#[test]
fn login_endpoint_preserves_api_error_message_for_code_220() {
    let transport = MockTransport::new(|request| {
        assert!(request.url.ends_with("/user/sdkLogin"));
        Ok(json!({"code": 220, "msg": "验证码错误或已过期"}).to_string())
    });
    let (response, token) = handle_login_http(
        "POST",
        "/login",
        "mobile=13800138000&code=000000",
        &transport,
    );
    assert_eq!(response.status, 200);
    assert!(token.is_none());
    assert!(response.body.contains("验证码错误或已过期"));
    assert!(!response.body.contains("登录已过期"));
}

#[test]
fn logout_then_web_login_returns_new_token() {
    let dir = temp_dir("logout-relogin");
    let settings = dir.join("settings.json");
    let path = config_path(&settings);
    save_token(&path, "old-token").unwrap();
    logout(&path).unwrap();
    assert!(!load_config(&path).unwrap().unwrap().has_token());

    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/gamer/role/list") {
            return Ok(ROLE_LIST_FIXTURE.to_string());
        }
        assert!(request.url.ends_with("/user/sdkLogin"));
        Ok(json!({"code": 200, "msg": "success", "data": {"token": "fresh-token"}}).to_string())
    });
    let (response, token) = handle_login_http(
        "POST",
        "/login",
        "mobile=13800138000&code=123456",
        &transport,
    );
    assert!(response.body.contains("\"ok\":true"));
    assert_eq!(token.as_deref(), Some("fresh-token"));
    let saved = save_token(&path, token.as_deref().unwrap()).unwrap();
    assert_eq!(saved.token, "fresh-token");
    assert!(saved.has_token());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn login_server_receives_callback_over_local_http() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/gamer/role/list") {
            return Ok(ROLE_LIST_FIXTURE.to_string());
        }
        Ok(json!({"code": 0, "data": {}}).to_string())
    });
    let (url_tx, url_rx) = std::sync::mpsc::channel::<String>();
    std::thread::scope(|scope| {
        let handle = scope.spawn(|| {
            let mut on_ready = |url: &str| {
                url_tx.send(url.to_string()).unwrap();
            };
            run_login_server(&transport, Duration::from_secs(5), &mut on_ready)
        });
        let url = url_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let address = url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let mut stream = TcpStream::connect(&address).unwrap();
        let body = "token=callback-token";
        let request = format!(
            "POST /token HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));
        let token = handle.join().unwrap().unwrap();
        assert_eq!(token, "callback-token");
    });
}

#[test]
fn login_token_save_fetch_accounts_switch_and_logout() {
    let dir = temp_dir("login-accounts");
    let settings = dir.join("settings.json");
    let path = config_path(&settings);
    assert!(save_token(&path, "   ").unwrap_err().contains("不能为空"));
    assert!(!path.exists());

    let saved = save_token(&path, "  secret-token  ").unwrap();
    assert_eq!(saved.token, "secret-token");
    assert!(saved.has_token());
    assert!(!format!("{saved:?}").contains("secret-token"));
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert_eq!(masked_token(&saved.token), "••••••••");
    assert!(!masked_token(&saved.token).contains("secret"));
    assert_eq!(masked_token("  "), "未绑定");

    let transport = MockTransport::new(|request| {
        assert!(request.url.ends_with("/gamer/role/list"));
        assert_eq!(header(request, "token"), Some("secret-token"));
        Ok(ROLE_LIST_FIXTURE.to_string())
    });
    let (mut config, roles) = fetch_accounts(&path, &transport).unwrap();
    assert_eq!(roles.len(), 2);
    let account = config.selected_account().unwrap();
    assert_eq!(account.role_id, "100000002");
    assert_eq!(account.server_id, "76402e5b20be2c39f095a152090afddc");
    assert_eq!(account.role_name, "漂泊者");
    assert!(config.b_at.is_empty());

    // 切换账号写入 selected_account，且派生 b-at 失效。
    config.b_at = "old-bat".into();
    save_config(&path, &config).unwrap();
    let switched = switch_account(&path, &roles[1]).unwrap();
    assert_eq!(switched.role_id, "100000003");
    assert_eq!(switched.role_name, "守岸人");
    assert!(switched.b_at.is_empty());
    let loaded = load_config(&path).unwrap().unwrap();
    assert_eq!(loaded.role_id, "100000003");
    assert_eq!(loaded.server_id, roles[1].server_id);

    // 再次读取列表保留已选角色，不被默认角色覆盖。
    let (config, _) = fetch_accounts(&path, &transport).unwrap();
    assert_eq!(config.role_id, "100000003");
    let unchanged = switch_account(&path, &roles[1]).unwrap();
    assert_eq!(unchanged.role_id, "100000003");

    // 缺少 roleId/serverId 的角色拒绝写入。
    let bad = GameRole {
        game_id: 3,
        role_id: String::new(),
        ..Default::default()
    };
    assert!(switch_account(&path, &bad).unwrap_err().contains("roleId"));

    let logged_out = logout(&path).unwrap();
    assert!(!logged_out.has_token());
    assert!(logged_out.b_at.is_empty());
    assert!(logged_out.role_id.is_empty());
    assert!(logged_out.server_id.is_empty());
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let loaded = load_config(&path).unwrap().unwrap();
    assert!(!loaded.has_token());
    assert!(
        fetch_accounts(&path, &transport)
            .unwrap_err()
            .contains("未绑定")
    );

    // 旧 token 的账号结果不能复活已退出的 token，也不能覆盖新 token。
    assert!(
        apply_accounts(&path, "secret-token-value", &roles)
            .unwrap_err()
            .contains("未绑定")
    );
    save_token(&path, "new-token").unwrap();
    let stale = apply_accounts(&path, "secret-token-value", &roles).unwrap_err();
    assert!(stale.contains("已变化"));
    let loaded = load_config(&path).unwrap().unwrap();
    assert_eq!(loaded.token, "new-token");
    assert!(loaded.role_id.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn login_server_can_be_cancelled() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let transport = MockTransport::new(|_| Ok(json!({"code": 0, "data": {}}).to_string()));
    let cancel = Arc::new(AtomicBool::new(false));
    let (url_tx, url_rx) = std::sync::mpsc::channel::<String>();
    std::thread::scope(|scope| {
        let cancel_thread = cancel.clone();
        let handle = scope.spawn(move || {
            let mut on_ready = |url: &str| {
                url_tx.send(url.to_string()).unwrap();
            };
            run_login_server_with_cancel(
                &transport,
                Duration::from_secs(5),
                &cancel_thread,
                &mut on_ready,
            )
        });
        let _url = url_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        cancel.store(true, Ordering::SeqCst);
        let error = handle.join().unwrap().unwrap_err();
        assert_eq!(error, LOGIN_CANCELLED);
    });
}

#[test]
fn login_server_times_out() {
    let transport = MockTransport::new(|_| Ok("{}".into()));
    let mut urls = Vec::new();
    let mut on_ready = |url: &str| urls.push(url.to_string());
    let error = run_login_server(&transport, Duration::from_millis(30), &mut on_ready).unwrap_err();
    assert!(error.contains("超时"));
    assert_eq!(urls.len(), 1);
    assert!(urls[0].starts_with("http://127.0.0.1:"));
}

fn json_fixture() -> Value {
    serde_json::from_str(DAILY_FIXTURE).unwrap()
}

fn fixture_value(name: &str) -> Value {
    let text = match name {
        "base_data.json" => include_str!("fixtures/base_data.json"),
        "role_data.json" => include_str!("fixtures/role_data.json"),
        "role_detail.json" => include_str!("fixtures/role_detail.json"),
        "tower.json" => include_str!("fixtures/tower.json"),
        "slash.json" => include_str!("fixtures/slash.json"),
        "matrix.json" => include_str!("fixtures/matrix.json"),
        "challenge.json" => include_str!("fixtures/challenge.json"),
        "base_data_real.json" => include_str!("fixtures/base_data_real.json"),
        "role_data_real.json" => include_str!("fixtures/role_data_real.json"),
        "role_detail_real.json" => include_str!("fixtures/role_detail_real.json"),
        "tower_index_real.json" => include_str!("fixtures/tower_index_real.json"),
        "tower_detail_real.json" => include_str!("fixtures/tower_detail_real.json"),
        "slash_index_real.json" => include_str!("fixtures/slash_index_real.json"),
        "slash_detail_real.json" => include_str!("fixtures/slash_detail_real.json"),
        "matrix_index_real.json" => include_str!("fixtures/matrix_index_real.json"),
        "matrix_detail_real.json" => include_str!("fixtures/matrix_detail_real.json"),
        "challenge_real.json" => include_str!("fixtures/challenge_real.json"),
        other => panic!("unknown fixture {other}"),
    };
    serde_json::from_str(text).unwrap()
}

#[test]
fn battle_fixtures_parse_all_models() {
    let base = parse_base_data(&fixture_value("base_data.json")).unwrap();
    assert_eq!(base.name, "测试漂泊者");
    assert_eq!(base.id, 100000001);
    assert_eq!(base.level, Some(80));
    assert_eq!(base.world_level, Some(8));
    assert_eq!(base.box_list.as_ref().unwrap()[0].as_ref().unwrap().num, 12);
    assert_eq!(
        base.treasure_box_list.as_ref().unwrap()[0]
            .as_ref()
            .unwrap()
            .name,
        "潮汐之遗"
    );
    assert!(base.is_full());

    let role_data = parse_role_data(&fixture_value("role_data.json")).unwrap();
    assert_eq!(role_data.role_list.len(), 2);
    assert_eq!(role_data.role_list[0].role_name, "测试角色");
    assert_eq!(role_data.show_to_guest, Some(true));

    let detail = parse_role_detail(&fixture_value("role_detail.json")).unwrap();
    assert_eq!(detail.role.role_name, "测试角色");
    assert_eq!(detail.weapon_data.weapon.weapon_name, "测试专武");
    assert_eq!(detail.chain_count(), 2);
    assert_eq!(detail.chain_name(), "二链");
    assert_eq!(detail.skill_level("常态攻击"), 9);
    assert_eq!(detail.skill_level("共鸣解放"), 7);
    assert_eq!(detail.skill_level("不存在"), 0);
    let phantom_list = detail
        .phantom_data
        .as_ref()
        .unwrap()
        .equip_phantom_list
        .as_ref()
        .unwrap();
    assert_eq!(phantom_list.len(), 2);
    assert!(phantom_list[1].is_none());
    let phantom = phantom_list[0].as_ref().unwrap();
    assert_eq!(phantom.cost, 4);
    assert_eq!(phantom.main_props.as_ref().unwrap().len(), 2);
    assert_eq!(phantom.all_props().len(), 7);
    assert_eq!(detail.active_branch_id, 2);
    assert_eq!(detail.role_attribute_list.len(), 1);
    assert_eq!(detail.role_attribute_list[0].attribute_name, "暴击");
    assert_eq!(detail.role_attribute_list[0].attribute_value, "50%");

    let tower_index = parse_tower_index(&fixture_value("tower.json")).unwrap();
    assert!(tower_index.is_unlock);
    assert_eq!(tower_index.season_end_time, Some(1768000000));
    let tower_detail = parse_tower_detail(&fixture_value("tower.json")).unwrap();
    assert_eq!(tower_detail.difficulty_list.as_ref().unwrap().len(), 2);
    let floor = &tower_detail.difficulty_list.as_ref().unwrap()[0].tower_area_list[0]
        .floor_list
        .as_ref()
        .unwrap()[0];
    assert_eq!(floor.role_list.as_ref().unwrap()[0].role_id, 1603);
    assert_eq!(
        floor.role_list.as_ref().unwrap()[0].skill_branch_index,
        Some(2)
    );

    let slash_index = parse_slash_index(&fixture_value("slash.json")).unwrap();
    assert!(slash_index.is_unlock);
    let slash_detail = parse_slash_detail(&fixture_value("slash.json")).unwrap();
    let challenge = &slash_detail.difficulty_list[0].challenge_list[0];
    assert_eq!(challenge.half_list.len(), 1);
    assert_eq!(challenge.half_list[0].buff_name, "测试增益");
    assert_eq!(challenge.half_list[0].role_list[0].role_id, 1603);
    assert_eq!(challenge.rank_grade(), "ss");
    assert_eq!(slash_detail.difficulty_list[0].all_score, 5500);

    let matrix_index = parse_matrix_index(&fixture_value("matrix.json")).unwrap();
    assert!(matrix_index.is_unlock);
    let matrix_detail = parse_matrix_detail(&fixture_value("matrix.json")).unwrap();
    assert_eq!(matrix_detail.mode_details[0].mode_id, 1);
    assert_eq!(matrix_detail.mode_details[0].boss_count, Some(10));
    assert_eq!(
        matrix_detail.mode_details[0].teams[0].buffs[0].buff_name,
        "测试buff"
    );
    assert_eq!(matrix_detail.mode_details[1].mode_id, 0);
    assert!(!matrix_detail.mode_details[1].has_record);

    let challenge = parse_challenge_details(&fixture_value("challenge.json")).unwrap();
    assert!(challenge.is_unlock && challenge.open);
    let records = &challenge.challenge_info["1"];
    assert_eq!(records[0].boss_name, "测试BOSS");
    assert_eq!(records[0].pass_time, 95);
    assert_eq!(records[0].roles.as_ref().unwrap()[0].role_name, "测试角色");
}

#[test]
fn new_endpoints_use_expected_paths_forms_and_headers() {
    let transport = MockTransport::new(|request| {
        let path = request.url.trim_start_matches("https://api.kurobbs.com");
        let fixture = match path {
            BASE_DATA_PATH => "base_data.json",
            ROLE_DATA_PATH => "role_data.json",
            ROLE_DETAIL_PATH => "role_detail.json",
            TOWER_INDEX_PATH | TOWER_DETAIL_PATH => "tower.json",
            SLASH_INDEX_PATH | SLASH_DETAIL_PATH => "slash.json",
            MATRIX_INDEX_PATH | MATRIX_DETAIL_PATH => "matrix.json",
            CHALLENGE_DETAIL_PATH => "challenge.json",
            other => panic!("unexpected path {other}"),
        };
        Ok(json!({"code": 0, "msg": "ok", "data": fixture_value(fixture)}).to_string())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = "bat-value".to_string();
    client
        .fetch_base_data("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_role_data("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    let detail = client
        .fetch_role_detail("tok", &mut b_at, "1603", "100000001", "srv")
        .unwrap();
    assert_eq!(detail.role.role_id, 1603);
    client
        .fetch_tower_index("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_tower_detail("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_slash_index("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_slash_detail("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_matrix_index("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    client
        .fetch_matrix_detail("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    let challenge = client
        .fetch_challenge_details("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    assert_eq!(challenge.challenge_info.len(), 1);

    let requests = transport.requests();
    assert_eq!(requests.len(), 10);
    for request in &requests {
        let form = form_map(&request.form);
        assert_eq!(form.get("gameId").map(String::as_str), Some("3"));
        assert_eq!(form.get("serverId").map(String::as_str), Some("srv"));
        assert_eq!(form.get("roleId").map(String::as_str), Some("100000001"));
        assert_eq!(header(request, "source"), Some("ios"));
        assert_eq!(header(request, "token"), None);
        assert_eq!(header(request, "did"), Some(""));
        assert_eq!(header(request, "b-at"), Some("bat-value"));
        assert!(header(request, "devCode").is_some());
        assert!(
            header(request, "User-Agent")
                .unwrap()
                .contains("KuroGameBox")
        );
        assert_eq!(
            form.len(),
            if request.url.ends_with(ROLE_DETAIL_PATH) {
                6
            } else {
                3
            }
        );
    }
    let detail_req = requests
        .iter()
        .find(|request| request.url.ends_with(ROLE_DETAIL_PATH))
        .unwrap();
    let form = form_map(&detail_req.form);
    assert_eq!(form.get("id").map(String::as_str), Some("1603"));
    assert_eq!(form.get("channelId").map(String::as_str), Some("19"));
    assert_eq!(form.get("countryCode").map(String::as_str), Some("1"));
}

#[test]
fn new_endpoint_refreshes_b_at_once_on_10903() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    CALLS.store(0, Ordering::SeqCst);
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/aki/roleBox/requestToken") {
            let form = form_map(&request.form);
            assert_eq!(form.get("roleId").map(String::as_str), Some("100000001"));
            assert_eq!(form.get("serverId").map(String::as_str), Some("srv"));
            assert_eq!(header(request, "b-at"), Some(""));
            return Ok(json!({"code": 0, "data": {"accessToken": "fresh-bat"}}).to_string());
        }
        assert!(request.url.ends_with(TOWER_DETAIL_PATH));
        let call = CALLS.fetch_add(1, Ordering::SeqCst);
        if call == 0 {
            assert_eq!(header(request, "b-at"), Some("stale-bat"));
            return Ok(json!({"code": CODE_BAT_EXPIRED, "msg": "数据令牌已失效"}).to_string());
        }
        assert_eq!(header(request, "b-at"), Some("fresh-bat"));
        Ok(json!({"code": 0, "data": fixture_value("tower.json")}).to_string())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = "stale-bat".to_string();
    let report = client
        .fetch_tower_detail("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    assert!(report.is_unlock);
    assert_eq!(b_at, "fresh-bat");
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}

#[test]
fn new_endpoints_map_220_and_geetest_errors() {
    let expired_transport = MockTransport::new(|_| {
        Ok(json!({"code": CODE_TOKEN_EXPIRED, "msg": "登录已过期", "data": null}).to_string())
    });
    let client = KuroClient::new(&expired_transport);
    let mut b_at = "bat".to_string();
    let error = client
        .fetch_base_data("tok", &mut b_at, "100000001", "srv")
        .unwrap_err();
    assert_eq!(error, KuroError::TokenExpired);

    let captcha_transport = MockTransport::new(|_| {
        Ok(json!({"code": 0, "msg": "ok", "data": {"geeTest": true}}).to_string())
    });
    let client = KuroClient::new(&captcha_transport);
    let error = client
        .fetch_challenge_details("tok", &mut b_at, "100000001", "srv")
        .unwrap_err();
    assert_eq!(error, KuroError::CaptchaRequired);
}

#[test]
fn real_fixtures_parse_all_new_endpoints() {
    let base = parse_base_data(&fixture_value("base_data_real.json")).unwrap();
    assert_eq!(base.name, "测试漂泊者");
    assert_eq!(base.id, 100000001);
    assert!(base.box_list.is_some());

    let role_data = parse_role_data(&fixture_value("role_data_real.json")).unwrap();
    assert!(!role_data.role_list.is_empty());

    let detail = parse_role_detail(&fixture_value("role_detail_real.json")).unwrap();
    assert_eq!(detail.role.role_id, 1402);
    assert_eq!(detail.weapon_data.weapon.weapon_id, 21020023);
    assert!(detail.weapon_data.main_prop_list.is_some());
    assert!(detail.equip_phantom_attribute_list.is_some());
    assert!(!detail.role_attribute_list.is_empty());
    assert!(!detail.skill_list.is_empty());

    let tower_index = parse_tower_index(&fixture_value("tower_index_real.json")).unwrap();
    assert!(tower_index.season_end_time.is_some());
    let tower_detail = parse_tower_detail(&fixture_value("tower_detail_real.json")).unwrap();
    assert!(!tower_detail.difficulty_list.unwrap_or_default().is_empty());

    let slash_index = parse_slash_index(&fixture_value("slash_index_real.json")).unwrap();
    assert!(!slash_index.difficulty_list.is_empty());
    let slash_detail = parse_slash_detail(&fixture_value("slash_detail_real.json")).unwrap();
    assert!(!slash_detail.difficulty_list.is_empty());

    let matrix_index = parse_matrix_index(&fixture_value("matrix_index_real.json")).unwrap();
    assert!(!matrix_index.mode_details.is_empty());
    let matrix_detail = parse_matrix_detail(&fixture_value("matrix_detail_real.json")).unwrap();
    assert!(
        matrix_detail.mode_details[0]
            .teams
            .iter()
            .any(|team| !team.buffs.is_empty())
    );

    let challenge = parse_challenge_details(&fixture_value("challenge_real.json")).unwrap();
    assert!(!challenge.challenge_info.is_empty());
}

#[test]
fn aki_box_requests_omit_token_header() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/aki/roleBox/requestToken") {
            return Ok(json!({"code": 0, "data": {"accessToken": "bat-value"}}).to_string());
        }
        Ok(json!({"code": 0, "data": fixture_value("base_data_real.json")}).to_string())
    });
    let client = KuroClient::new(&transport);
    let mut b_at = String::new();
    client
        .fetch_base_data("tok", &mut b_at, "100000001", "srv")
        .unwrap();
    let requests = transport.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(header(&requests[0], "token"), Some("tok"));
    assert_eq!(header(&requests[1], "token"), None);
    assert_eq!(header(&requests[1], "b-at"), Some("bat-value"));
}

fn scoring_weights() -> EchoWeights {
    let mut weights = EchoWeights::default();
    weights.main_cost1.insert("攻击%".into(), 0.4);
    weights.main_cost3.insert("攻击".into(), 0.025);
    weights.main_cost3.insert("攻击%".into(), 0.275);
    weights.main_cost3.insert("属性伤害加成".into(), 0.275);
    weights.main_cost4.insert("攻击".into(), 0.025);
    weights.main_cost4.insert("攻击%".into(), 0.275);
    weights.main_cost4.insert("暴击".into(), 0.5);
    weights.main_cost4.insert("暴击伤害".into(), 0.25);
    weights.sub.insert("攻击".into(), 0.1);
    weights.sub.insert("攻击%".into(), 1.1);
    weights.sub.insert("暴击".into(), 2.0);
    weights.sub.insert("暴击伤害".into(), 1.0);
    weights.sub.insert("技能伤害加成".into(), 1.1);
    weights.sub.insert("共鸣效率".into(), 0.15);
    weights.skill = [0.65, 0.0, 0.0, 0.25];
    weights.max_raw.insert(1, 76.254);
    weights.max_raw.insert(3, 79.804);
    weights.max_raw.insert(4, 83.804);
    weights
}

#[test]
fn panel_and_echo_grade_thresholds_match_rules() {
    assert_eq!(panel_grade(130.0), "sss");
    assert_eq!(panel_grade(125.0), "sss");
    assert_eq!(panel_grade(124.99), "ss");
    assert_eq!(panel_grade(115.0), "ss");
    assert_eq!(panel_grade(114.99), "s");
    assert_eq!(panel_grade(105.0), "s");
    assert_eq!(panel_grade(104.99), "a");
    assert_eq!(panel_grade(90.0), "a");
    assert_eq!(panel_grade(89.99), "b");
    assert_eq!(panel_grade(72.0), "b");
    assert_eq!(panel_grade(71.99), "c");
    assert_eq!(panel_grade(0.0), "c");

    assert_eq!(echo_grade(23.99), "c");
    assert_eq!(echo_grade(24.0), "b");
    assert_eq!(echo_grade(30.0), "a");
    assert_eq!(echo_grade(35.0), "s");
    assert_eq!(echo_grade(39.0), "ss");
    assert_eq!(echo_grade(42.0), "sss");
    assert_eq!(echo_grade(49.95), "sss");
    assert_eq!(echo_grade(50.0), "sss");

    assert_eq!(total_echo_grade(119.99), "c");
    assert_eq!(total_echo_grade(120.0), "b");
    assert_eq!(total_echo_grade(150.0), "a");
    assert_eq!(total_echo_grade(175.0), "s");
    assert_eq!(total_echo_grade(195.0), "ss");
    assert_eq!(total_echo_grade(210.0), "sss");
    assert_eq!(total_echo_grade(250.0), "sss");
    assert_eq!(ratio_grade(0.0), "c");
}

#[test]
fn echo_scoring_and_entry_rules_match_facts() {
    let weights = scoring_weights();
    assert_eq!(
        stat_raw_score(
            3,
            &StatProp::new("湮灭伤害加成", "30%"),
            true,
            &weights,
            Some("湮灭")
        ),
        8.25
    );
    assert_eq!(
        stat_raw_score(
            3,
            &StatProp::new("湮灭伤害加成", "30%"),
            true,
            &weights,
            Some("冷凝")
        ),
        0.0
    );
    assert_eq!(
        stat_raw_score(
            3,
            &StatProp::new("属性伤害加成", "30%"),
            true,
            &weights,
            None
        ),
        8.25
    );
    assert_eq!(
        stat_raw_score(4, &StatProp::new("暴击", "22%"), true, &weights, None),
        11.0
    );
    assert_eq!(
        stat_raw_score(1, &StatProp::new("攻击%", "18%"), true, &weights, None),
        7.2
    );
    assert_eq!(
        stat_raw_score(4, &StatProp::new("暴击", "6.3%"), false, &weights, None),
        12.6
    );
    assert!(
        (stat_raw_score(
            4,
            &StatProp::new("普攻伤害加成", "6.4%"),
            false,
            &weights,
            None
        ) - 4.576)
            .abs()
            < 1e-9
    );
    assert!(
        (stat_raw_score(
            4,
            &StatProp::new("共鸣解放伤害加成", "6.4%"),
            false,
            &weights,
            None
        ) - 1.76)
            .abs()
            < 1e-9
    );
    assert_eq!(
        stat_raw_score(
            4,
            &StatProp::new("重击伤害加成", "6.4%"),
            false,
            &weights,
            None
        ),
        0.0
    );
    assert!(
        (stat_raw_score(
            4,
            &StatProp::new("技能伤害加成", "6.4%"),
            false,
            &weights,
            None
        ) - 7.04)
            .abs()
            < 1e-9
    );
    assert_eq!(
        stat_raw_score(
            4,
            &StatProp::new("属性伤害加成", "30%"),
            false,
            &weights,
            None
        ),
        0.0
    );
    assert_eq!(
        stat_raw_score(4, &StatProp::new("未知词条", "10%"), false, &weights, None),
        0.0
    );

    let mains = [
        StatProp::new("暴击伤害", "44%"),
        StatProp::new("攻击", "100"),
    ];
    let subs = [
        StatProp::new("暴击", "6.3%"),
        StatProp::new("暴击", "6.3%"),
        StatProp::new("暴击伤害", "12.6%"),
        StatProp::new("攻击%", "6.4%"),
        StatProp::new("技能伤害加成", "6.4%"),
        StatProp::new("共鸣效率", "6.8%"),
        StatProp::new("生命", "320"),
    ];
    let score = score_echo(4, &mains, &subs, &weights, None).unwrap();
    assert!((score.raw - 66.4).abs() < 1e-9);
    assert_eq!(score.score, 39.61);
    assert_eq!(score.grade, "ss");
    assert_eq!(score.main.len(), 2);
    assert_eq!(score.sub.len(), 7);
    assert_eq!(score.main[0].scaled, 6.56);
    assert_eq!(score.sub[0].scaled, 7.51);
    assert_eq!(score.sub[6].scaled, 0.0);

    assert!(score_echo(2, &mains, &subs, &weights, None).is_none());
}

#[test]
fn total_echo_score_caps_single_and_total() {
    let echo = |score: f64| EchoScore {
        raw: 0.0,
        score,
        grade: "c",
        main: Vec::new(),
        sub: Vec::new(),
    };
    assert_eq!(total_echo_score(&[echo(49.96)]), 50.0);
    assert_eq!(total_echo_score(&[echo(49.94)]), 49.94);
    assert_eq!(
        total_echo_score(&[
            echo(50.0),
            echo(50.0),
            echo(50.0),
            echo(50.0),
            echo(50.0),
            echo(50.0)
        ]),
        250.0
    );
    assert_eq!(
        total_echo_score(&[
            echo(42.03),
            echo(42.03),
            echo(42.03),
            echo(42.03),
            echo(42.03)
        ]),
        210.15
    );
}

#[test]
fn conditional_weight_selection_prefers_matching_code() {
    let mut entries = BTreeMap::new();
    entries.insert("1603".to_string(), "cw_unconditional".to_string());
    entries.insert("1603[00,61]".to_string(), "cw_conditional".to_string());
    entries.insert("1102[00]".to_string(), "cw_other".to_string());
    entries.insert("1501".to_string(), "cw_rover".to_string());

    assert_eq!(
        select_weight(&entries, "1603", Some("61")),
        Some("cw_conditional")
    );
    assert_eq!(
        select_weight(&entries, "1603", Some("00")),
        Some("cw_conditional")
    );
    assert_eq!(
        select_weight(&entries, "1603", Some("20")),
        Some("cw_unconditional")
    );
    assert_eq!(
        select_weight(&entries, "1603", None),
        Some("cw_unconditional")
    );
    assert_eq!(select_weight(&entries, "1102", Some("61")), None);
    assert_eq!(
        select_weight(&entries, "1102", Some("00")),
        Some("cw_other")
    );
    assert_eq!(select_weight(&entries, "9999", Some("00")), None);
    assert_eq!(select_weight(&entries, "1502", None), Some("cw_rover"));
    assert_eq!(
        select_weight(&entries, "1501", Some("00")),
        Some("cw_rover")
    );

    assert_eq!(config_code(2, 1, true), "21");
    assert_eq!(config_code(2, 1, false), "20");
    assert_eq!(config_code(8, 9, true), "65");
    assert_eq!(config_code(0, 9, false), "00");
}

#[test]
fn energy_factor_anchors_and_panel_score_follow_rules() {
    let params = PanelScoreParams::default();
    assert!((energy_factor(0.0, &params) - 0.7).abs() < 1e-9);
    assert!((energy_factor(100.0, &params) - 0.7).abs() < 1e-9);
    assert!((energy_factor(110.0, &params) - 0.8).abs() < 1e-9);
    assert!((energy_factor(120.0, &params) - 1.0).abs() < 1e-9);
    assert!((energy_factor(125.0, &params) - 1.025).abs() < 1e-9);
    assert!((energy_factor(200.0, &params) - 1.025).abs() < 1e-9);

    let target = PanelStats {
        base_main: 1000.0,
        main_percent: 0.5,
        main_flat: 0.0,
        crit_rate: 0.5,
        crit_dmg: 1.0,
        elemental_bonus: 0.3,
        damage_bonus: 0.2,
        skill_bonuses: [0.0; 4],
        energy_regen: 120.0,
    };
    let full = panel_score(&target, &target, &params);
    assert_eq!(full.score, 150.0);
    assert_eq!(full.grade, "sss");

    let mut weaker = target.clone();
    weaker.crit_rate = 0.25;
    weaker.crit_dmg = 0.5;
    let mid = panel_score(&weaker, &target, &params);
    assert_eq!(mid.score, 112.5);
    assert_eq!(mid.grade, "s");

    let mut low_energy = weaker.clone();
    low_energy.energy_regen = 100.0;
    let low = panel_score(&low_energy, &target, &params);
    assert_eq!(low.score, 78.75);
    assert_eq!(low.grade, "b");

    let mut over = target.clone();
    over.crit_rate = 1.0;
    assert_eq!(panel_score(&over, &target, &params).score, 150.0);

    over.base_main = f64::NAN;
    assert_eq!(panel_score(&over, &target, &params).score, 0.0);
}

fn form_map(form: &[(String, String)]) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for (key, value) in form {
        map.insert(key.clone(), value.clone());
    }
    map
}

fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

#[test]
fn form_encoding_round_trips() {
    let fields = vec![
        ("mobile".to_string(), "13800138000".to_string()),
        ("geeTestData".to_string(), "{\"a\":\"b c\"}".to_string()),
    ];
    let encoded = encode_form(&fields);
    let decoded = decode_form(&encoded);
    assert_eq!(decoded, fields);
}
