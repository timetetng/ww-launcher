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
    parse_daily, pick_wuwa_role,
};
use super::config::{
    DailySnapshot, KurobbsConfig, config_path, load_config, load_snapshot, save_config,
    save_snapshot,
};
use super::http::{HttpRequest, Transport, decode_form, encode_form};
use super::login::{handle_login_http, run_login_server};
use super::model::DailyData;

const DAILY_FIXTURE: &str = include_str!("fixtures/daily.json");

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
