use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::api::{
    CODE_BAT_EXPIRED, CODE_TOKEN_EXPIRED, KuroClient, KuroError, fetch_daily_with_refresh,
    find_wuwa_role, parse_daily, pick_wuwa_role,
};
use super::config::{
    DailySnapshot, KurobbsConfig, config_path, load_config, load_snapshot, save_config,
    save_snapshot, snapshot_path, snapshot_path_in,
};
use super::http::{HttpRequest, Transport, decode_form, encode_form};
use super::login::{handle_login_http, run_login_server};
use super::model::{DailyData, GameRole};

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
        fetched_at: 100,
        role_id: "100000002".into(),
        server_id: "srv-a".into(),
        data: DailyData::from_fixture(),
    };
    let snapshot_b = DailySnapshot {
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
fn snapshot_round_trip_with_timestamp() {
    let dir = temp_dir("snapshot");
    let path = dir.join("daily.json");
    let data: DailyData = parse_daily(&serde_json::from_str(DAILY_FIXTURE).unwrap()).unwrap();
    let snapshot = DailySnapshot {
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
fn login_callback_via_h5_endpoint_returns_token() {
    let transport = MockTransport::new(|request| {
        if request.url.ends_with("/user/getSmsCodeForH5") {
            return Ok(json!({"code": 0, "data": {"geeTest": false}}).to_string());
        }
        Ok(json!({"code": 0, "data": {"token": "web-login-token", "userId": "1"}}).to_string())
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
    assert_eq!(token.as_deref(), Some("web-login-token"));
    let requests = transport.requests();
    let login = requests
        .iter()
        .find(|r| r.url.ends_with("/user/loginForH5"))
        .unwrap();
    assert_eq!(header(login, "Source"), Some("h5"));
    let form = form_map(&login.form);
    assert_eq!(form.get("mobile").map(String::as_str), Some("13800138000"));
    assert_eq!(form.get("code").map(String::as_str), Some("123456"));
    assert!(!form.contains_key("devCode"));

    let (response, token) = handle_login_http("POST", "/token", "token=manual%2Dtoken", &transport);
    assert_eq!(response.status, 200);
    assert_eq!(token.as_deref(), Some("manual-token"));
}

#[test]
fn login_server_receives_callback_over_local_http() {
    let transport = MockTransport::new(|_| Ok(json!({"code": 0, "data": {}}).to_string()));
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
