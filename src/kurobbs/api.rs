//! 库街区接口请求、响应码处理与响应解析。

use std::fmt;

use serde_json::Value;

use super::battle::{
    BaseData, ChallengeReport, MatrixReport, RoleData, RoleDetail, SlashReport, TowerReport,
    parse_base_data, parse_challenge_details, parse_matrix_detail, parse_matrix_index,
    parse_role_data, parse_role_detail, parse_slash_detail, parse_slash_index, parse_tower_detail,
    parse_tower_index,
};
use super::http::{HttpRequest, Transport};
use super::model::{DailyData, GameRole};

pub const BASE_URL: &str = "https://api.kurobbs.com";
pub const GAME_ID_WUWA: i64 = 3;

pub const SMS_CODE_PATH: &str = "/user/getSmsCodeForH5";
pub const LOGIN_PATH: &str = "/user/sdkLogin";
pub const ROLE_LIST_PATH: &str = "/gamer/role/list";
pub const REQUEST_TOKEN_PATH: &str = "/aki/roleBox/requestToken";
pub const DAILY_PATH: &str = "/gamer/widget/game3/getData";
pub const SIGN_IN_PATH: &str = "/encourage/signIn/v2";
pub const SIGN_IN_STATUS_PATH: &str = "/encourage/signIn/initSignInV2";
pub const BASE_DATA_PATH: &str = "/aki/roleBox/akiBox/baseData";
pub const ROLE_DATA_PATH: &str = "/aki/roleBox/akiBox/roleData";
pub const ROLE_DETAIL_PATH: &str = "/aki/roleBox/akiBox/getRoleDetail";
pub const TOWER_INDEX_PATH: &str = "/aki/roleBox/akiBox/towerIndex";
pub const TOWER_DETAIL_PATH: &str = "/aki/roleBox/akiBox/towerDataDetail";
pub const SLASH_INDEX_PATH: &str = "/aki/roleBox/akiBox/slashIndex";
pub const SLASH_DETAIL_PATH: &str = "/aki/roleBox/akiBox/slashDetail";
pub const MATRIX_INDEX_PATH: &str = "/aki/roleBox/akiBox/newTowerIndex";
pub const MATRIX_DETAIL_PATH: &str = "/aki/roleBox/akiBox/newTowerDetail";
pub const CHALLENGE_DETAIL_PATH: &str = "/aki/roleBox/akiBox/challengeDetails";

pub const IOS_USER_AGENT: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)  KuroGameBox/4.0.0";
const DEFAULT_DEV_CODE: &str = "127.0.0.1, Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko)  KuroGameBox/4.0.0";

pub const CODE_TOKEN_EXPIRED: i64 = 220;
pub const CODE_BAT_EXPIRED: i64 = 10903;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KuroError {
    TokenExpired,
    BatExpired,
    CaptchaRequired,
    Api { code: i64, message: String },
    Json,
    Parse(String),
    Http(String),
    Config(String),
    NotLoggedIn,
    NoRole,
    RoleNotFound(String),
}

impl fmt::Display for KuroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenExpired => {
                write!(f, "库街区登录已过期，请重新运行 ww-launcher kurobbs login")
            }
            Self::BatExpired => write!(f, "库街区数据令牌（b-at）已失效"),
            Self::CaptchaRequired => write!(
                f,
                "库街区触发了极验滑块验证，请先在库街区网页或 APP 中操作一次完成验证，然后再试"
            ),
            Self::Api { code, message } => {
                if message.is_empty() {
                    write!(f, "库街区接口返回错误 {code}")
                } else {
                    write!(f, "库街区接口返回错误 {code}：{message}")
                }
            }
            Self::Json => write!(f, "库街区接口返回不是有效 JSON"),
            Self::Parse(message) => write!(f, "库街区响应解析失败：{message}"),
            Self::Http(message) => write!(f, "库街区接口请求失败：{message}"),
            Self::Config(message) => write!(f, "库街区配置错误：{message}"),
            Self::NotLoggedIn => {
                write!(f, "尚未登录库街区账号，请先运行 ww-launcher kurobbs login")
            }
            Self::NoRole => write!(f, "库街区账号下没有鸣潮角色"),
            Self::RoleNotFound(role_id) => {
                write!(f, "库街区账号下没有角色 {role_id}")
            }
        }
    }
}

impl std::error::Error for KuroError {}

impl From<String> for KuroError {
    fn from(message: String) -> Self {
        Self::Config(message)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInResult {
    Signed,
    AlreadySigned,
}

#[derive(Clone, Copy)]
enum AuthMode {
    WithToken,
    BoxOnly,
}

pub struct KuroClient<'a> {
    transport: &'a dyn Transport,
    base_url: String,
}

impl<'a> KuroClient<'a> {
    pub fn new(transport: &'a dyn Transport) -> Self {
        let base_url = std::env::var("WW_LAUNCHER_KUROBBS_BASE_URL")
            .ok()
            .map(|value| value.trim().trim_end_matches('/').to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| BASE_URL.to_string());
        Self {
            transport,
            base_url,
        }
    }

    pub fn with_base_url(transport: &'a dyn Transport, base_url: &str) -> Self {
        Self {
            transport,
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    fn post(
        &self,
        path: &str,
        headers: Vec<(&str, &str)>,
        form: Vec<(&str, &str)>,
    ) -> Result<String, KuroError> {
        let request = HttpRequest {
            url: format!("{}{}", self.base_url, path),
            headers: headers
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
            form: form
                .into_iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        };
        self.transport.post_form(&request).map_err(KuroError::Http)
    }

    pub fn send_sms_code(&self, mobile: &str, geetest_data: &str) -> Result<(), KuroError> {
        let body = self.post(
            SMS_CODE_PATH,
            h5_login_headers(),
            vec![("mobile", mobile), ("geeTestData", geetest_data)],
        )?;
        parse_login_envelope(&body)?;
        Ok(())
    }

    pub fn login_by_sms(&self, mobile: &str, code: &str) -> Result<String, KuroError> {
        let body = self.post(
            LOGIN_PATH,
            app_login_headers(),
            vec![
                ("mobile", mobile),
                ("code", code),
                ("devCode", APP_DEV_CODE),
                ("gameList", ""),
            ],
        )?;
        let envelope = parse_login_envelope(&body)?;
        let token = envelope
            .data
            .get("token")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if token.is_empty() {
            return Err(KuroError::Api {
                code: envelope.code,
                message: "登录响应缺少 token".into(),
            });
        }
        Ok(token)
    }

    pub fn role_list(&self, token: &str) -> Result<Vec<GameRole>, KuroError> {
        let headers = self.game_headers(token, "");
        let body = self.post(ROLE_LIST_PATH, headers, vec![("gameId", "3")])?;
        let envelope = parse_envelope(&body)?;
        let items = envelope.data.as_array().ok_or(KuroError::Json)?;
        let mut roles = Vec::new();
        for (index, item) in items.iter().enumerate() {
            let game_id = item.get("gameId").and_then(Value::as_i64).unwrap_or(0);
            if game_id != 0 && game_id != GAME_ID_WUWA {
                continue;
            }
            let role = serde_json::from_value::<GameRole>(item.clone()).map_err(|error| {
                KuroError::Parse(format!("角色列表第 {} 项：{error}", index + 1))
            })?;
            roles.push(role);
        }
        Ok(roles)
    }

    pub fn request_b_at(
        &self,
        token: &str,
        role_id: &str,
        server_id: &str,
    ) -> Result<String, KuroError> {
        let headers = self.game_headers(token, "");
        let body = self.post(
            REQUEST_TOKEN_PATH,
            headers,
            vec![("serverId", server_id), ("roleId", role_id)],
        )?;
        let envelope = parse_envelope(&body)?;
        let access_token = envelope
            .data
            .get("accessToken")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if access_token.is_empty() {
            return Err(KuroError::Api {
                code: envelope.code,
                message: "数据令牌响应缺少 accessToken".into(),
            });
        }
        Ok(access_token)
    }

    pub fn fetch_daily_raw(
        &self,
        token: &str,
        b_at: &str,
        role_id: &str,
        server_id: &str,
    ) -> Result<Value, KuroError> {
        let headers = self.headers_with_b_at(token, b_at);
        let body = self.post(
            DAILY_PATH,
            headers,
            vec![
                ("type", "2"),
                ("sizeType", "1"),
                ("gameId", "3"),
                ("serverId", server_id),
                ("roleId", role_id),
            ],
        )?;
        let envelope = parse_envelope(&body)?;
        Ok(envelope.data)
    }

    pub fn sign_in_status(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<bool, KuroError> {
        if b_at.trim().is_empty() {
            *b_at = self.request_b_at(token, role_id, server_id)?;
        }
        let request = |b_at_value: &str| -> Result<bool, KuroError> {
            let body = self.post(
                SIGN_IN_STATUS_PATH,
                self.sign_in_headers(token, b_at_value),
                vec![
                    ("gameId", "3"),
                    ("serverId", server_id),
                    ("roleId", role_id),
                ],
            )?;
            let envelope = parse_envelope(&body)?;
            Ok(envelope
                .data
                .get("isSigIn")
                .and_then(Value::as_bool)
                .unwrap_or(false))
        };
        match request(b_at.as_str()) {
            Err(KuroError::BatExpired) => {
                *b_at = self.request_b_at(token, role_id, server_id)?;
                request(b_at.as_str())
            }
            other => other,
        }
    }

    pub fn sign_in(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
        month: &str,
    ) -> Result<SignInResult, KuroError> {
        if b_at.trim().is_empty() {
            *b_at = self.request_b_at(token, role_id, server_id)?;
        }
        let request = |b_at_value: &str| -> Result<SignInResult, KuroError> {
            let body = self.post(
                SIGN_IN_PATH,
                self.sign_in_headers(token, b_at_value),
                vec![
                    ("gameId", "3"),
                    ("serverId", server_id),
                    ("roleId", role_id),
                    ("reqMonth", month),
                ],
            )?;
            match parse_envelope(&body) {
                Ok(_) => Ok(SignInResult::Signed),
                Err(KuroError::Api { code: 1511, .. }) => Ok(SignInResult::AlreadySigned),
                Err(error) => Err(error),
            }
        };
        match request(b_at.as_str()) {
            Err(KuroError::BatExpired) => {
                *b_at = self.request_b_at(token, role_id, server_id)?;
                request(b_at.as_str())
            }
            other => other,
        }
    }

    pub fn fetch_base_data(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<BaseData, KuroError> {
        let data = self.fetch_game_value(
            BASE_DATA_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_base_data(&data)
    }

    pub fn fetch_role_data(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<RoleData, KuroError> {
        let data = self.fetch_game_value(
            ROLE_DATA_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_role_data(&data)
    }

    pub fn fetch_role_detail(
        &self,
        token: &str,
        b_at: &mut String,
        char_id: &str,
        role_id: &str,
        server_id: &str,
    ) -> Result<RoleDetail, KuroError> {
        let data = self.fetch_game_value(
            ROLE_DETAIL_PATH,
            token,
            b_at,
            role_id,
            server_id,
            vec![("channelId", "19"), ("countryCode", "1"), ("id", char_id)],
            AuthMode::BoxOnly,
        )?;
        parse_role_detail(&data)
    }

    pub fn fetch_tower_index(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<TowerReport, KuroError> {
        let data = self.fetch_game_value(
            TOWER_INDEX_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_tower_index(&data)
    }

    pub fn fetch_tower_detail(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<TowerReport, KuroError> {
        let data = self.fetch_game_value(
            TOWER_DETAIL_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_tower_detail(&data)
    }

    pub fn fetch_slash_index(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<SlashReport, KuroError> {
        let data = self.fetch_game_value(
            SLASH_INDEX_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_slash_index(&data)
    }

    pub fn fetch_slash_detail(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<SlashReport, KuroError> {
        let data = self.fetch_game_value(
            SLASH_DETAIL_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_slash_detail(&data)
    }

    pub fn fetch_matrix_index(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<MatrixReport, KuroError> {
        let data = self.fetch_game_value(
            MATRIX_INDEX_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_matrix_index(&data)
    }

    pub fn fetch_matrix_detail(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<MatrixReport, KuroError> {
        let data = self.fetch_game_value(
            MATRIX_DETAIL_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_matrix_detail(&data)
    }

    pub fn fetch_challenge_details(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<ChallengeReport, KuroError> {
        let data = self.fetch_game_value(
            CHALLENGE_DETAIL_PATH,
            token,
            b_at,
            role_id,
            server_id,
            Vec::new(),
            AuthMode::BoxOnly,
        )?;
        parse_challenge_details(&data)
    }

    fn fetch_game_value(
        &self,
        path: &str,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
        extra: Vec<(&str, &str)>,
        auth: AuthMode,
    ) -> Result<Value, KuroError> {
        Ok(self
            .fetch_game_entry(path, token, b_at, role_id, server_id, extra, auth)?
            .1)
    }

    pub fn fetch_box_with_code(
        &self,
        path: &str,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
        extra: Vec<(&str, &str)>,
    ) -> Result<(i64, Value), KuroError> {
        self.fetch_game_entry(
            path,
            token,
            b_at,
            role_id,
            server_id,
            extra,
            AuthMode::BoxOnly,
        )
    }

    pub(crate) fn fetch_daily_with_code(
        &self,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
    ) -> Result<(i64, Value), KuroError> {
        self.fetch_game_entry(
            DAILY_PATH,
            token,
            b_at,
            role_id,
            server_id,
            vec![("type", "2"), ("sizeType", "1")],
            AuthMode::WithToken,
        )
    }

    fn fetch_game_entry(
        &self,
        path: &str,
        token: &str,
        b_at: &mut String,
        role_id: &str,
        server_id: &str,
        extra: Vec<(&str, &str)>,
        auth: AuthMode,
    ) -> Result<(i64, Value), KuroError> {
        if b_at.trim().is_empty() {
            *b_at = self.request_b_at(token, role_id, server_id)?;
        }
        let request = |b_at_value: &str| -> Result<(i64, Value), KuroError> {
            let mut form = vec![
                ("gameId", "3"),
                ("serverId", server_id),
                ("roleId", role_id),
            ];
            form.extend(extra.iter().copied());
            let headers = match auth {
                AuthMode::WithToken => self.game_headers(token, b_at_value),
                AuthMode::BoxOnly => self.box_headers(b_at_value),
            };
            let body = self.post(path, headers, form)?;
            let envelope = parse_envelope(&body)?;
            Ok((envelope.code, envelope.data))
        };
        let first = request(b_at.as_str());
        match first {
            Err(KuroError::BatExpired) => {
                *b_at = self.request_b_at(token, role_id, server_id)?;
                request(b_at.as_str())
            }
            other => other,
        }
    }

    fn base_headers<'b>(&self, b_at: &'b str) -> Vec<(&'static str, &'b str)> {
        vec![
            ("source", "ios"),
            ("User-Agent", IOS_USER_AGENT),
            ("devCode", DEFAULT_DEV_CODE),
            ("did", ""),
            ("b-at", b_at),
        ]
    }

    fn game_headers<'b>(&self, token: &'b str, b_at: &'b str) -> Vec<(&'static str, &'b str)> {
        let mut headers = self.base_headers(b_at);
        headers.push(("token", token));
        headers
    }

    fn box_headers<'b>(&self, b_at: &'b str) -> Vec<(&'static str, &'b str)> {
        self.base_headers(b_at)
    }

    fn headers_with_b_at<'b>(&self, token: &'b str, b_at: &'b str) -> Vec<(&'static str, &'b str)> {
        self.game_headers(token, b_at)
    }

    fn sign_in_headers<'b>(&self, token: &'b str, b_at: &'b str) -> Vec<(&'static str, &'b str)> {
        let mut headers = self.game_headers(token, b_at);
        headers.push(("devcode", ""));
        headers.push(("version", "4.0.0"));
        headers
    }
}

const APP_DEV_CODE: &str = "2fba3859fe9bfe9099f2696b8648c2c6";

fn app_login_headers() -> Vec<(&'static str, &'static str)> {
    vec![
        ("osversion", "Android"),
        ("devcode", APP_DEV_CODE),
        ("distinct_id", "765485e7-30ce-4496-9a9c-a2ac1c03c02c"),
        ("countrycode", "CN"),
        ("ip", "10.0.2.233"),
        ("model", "2211133C"),
        ("source", "android"),
        ("lang", "zh-Hans"),
        ("version", "1.0.9"),
        ("versioncode", "1090"),
        ("User-Agent", "okhttp/3.10.0"),
    ]
}

fn h5_login_headers() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Source", "h5"),
        ("User-Agent", IOS_USER_AGENT),
        ("devCode", DEFAULT_DEV_CODE),
        ("version", "4.0.0"),
        ("Origin", "https://www.kurobbs.com"),
        ("Referer", "https://www.kurobbs.com/"),
    ]
}

struct Envelope {
    code: i64,
    data: Value,
}

fn parse_envelope(body: &str) -> Result<Envelope, KuroError> {
    parse_envelope_with(body, true)
}

fn parse_login_envelope(body: &str) -> Result<Envelope, KuroError> {
    parse_envelope_with(body, false)
}

fn parse_envelope_with(body: &str, map_token_expired: bool) -> Result<Envelope, KuroError> {
    let value: Value = serde_json::from_str(body).map_err(|_| KuroError::Json)?;
    let object = value.as_object().ok_or(KuroError::Json)?;
    let code = object
        .get("code")
        .and_then(Value::as_i64)
        .ok_or(KuroError::Json)?;
    let msg = object
        .get("msg")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut data = object.get("data").cloned().unwrap_or(Value::Null);
    if let Value::String(text) = &data {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            data = parsed;
        }
    }
    match code {
        CODE_TOKEN_EXPIRED if map_token_expired => return Err(KuroError::TokenExpired),
        CODE_BAT_EXPIRED => return Err(KuroError::BatExpired),
        0 | 200 => {}
        other => {
            return Err(KuroError::Api {
                code: other,
                message: msg,
            });
        }
    }
    if data
        .as_object()
        .and_then(|map| map.get("geeTest"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        return Err(KuroError::CaptchaRequired);
    }
    Ok(Envelope { code, data })
}

/// 拉取每日数据；b-at 为空时先派生，遇到 10903 自动刷新一次并重试。
pub fn fetch_daily_with_refresh(
    client: &KuroClient<'_>,
    token: &str,
    b_at: &mut String,
    role_id: &str,
    server_id: &str,
) -> Result<DailyData, KuroError> {
    let (_, data) = client.fetch_daily_with_code(token, b_at, role_id, server_id)?;
    parse_daily(&data)
}

pub fn fetch_daily_with_code(
    client: &KuroClient<'_>,
    token: &str,
    b_at: &mut String,
    role_id: &str,
    server_id: &str,
) -> Result<(i64, DailyData), KuroError> {
    let (code, data) = client.fetch_daily_with_code(token, b_at, role_id, server_id)?;
    Ok((code, parse_daily(&data)?))
}

pub fn parse_daily(data: &Value) -> Result<DailyData, KuroError> {
    serde_json::from_value(data.clone())
        .map_err(|error| KuroError::Parse(format!("每日数据：{error}")))
}

pub fn pick_wuwa_role(roles: &[GameRole]) -> Option<&GameRole> {
    let wuwa = roles
        .iter()
        .filter(|role| role.game_id == GAME_ID_WUWA && !role.role_id.is_empty())
        .collect::<Vec<_>>();
    if !wuwa.is_empty() {
        return wuwa
            .iter()
            .copied()
            .find(|role| role.is_default)
            .or_else(|| wuwa.first().copied());
    }
    roles.iter().find(|role| !role.role_id.is_empty())
}

pub fn find_wuwa_role<'a>(roles: &'a [GameRole], role_id: &str) -> Option<&'a GameRole> {
    roles.iter().find(|role| {
        role.role_id == role_id
            && !role.server_id.is_empty()
            && (role.game_id == 0 || role.game_id == GAME_ID_WUWA)
    })
}
