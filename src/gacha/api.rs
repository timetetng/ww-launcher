//! 抽卡接口请求体、响应解析与分页合并。

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::model::{GachaRecord, pool_name};
use super::url::ParsedGachaUrl;

pub const ENDPOINT_CN: &str = "https://gmserver-api.aki-game2.com/gacha/record/query";
pub const ENDPOINT_NET: &str = "https://gmserver-api.aki-game2.net/gacha/record/query";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GachaRequestBody {
    #[serde(rename = "playerId")]
    pub player_id: String,
    #[serde(rename = "cardPoolType")]
    pub card_pool_type: u32,
    #[serde(rename = "serverId")]
    pub server_id: String,
    #[serde(rename = "languageCode")]
    pub language_code: String,
    #[serde(rename = "recordId")]
    pub record_id: String,
    #[serde(rename = "cardPoolId")]
    pub card_pool_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    Json(String),
    Api { code: i64, message: String },
    Http(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(f, "抽卡接口返回不是有效 JSON：{message}"),
            Self::Api { code, message } => write!(f, "抽卡接口返回错误 {code}：{message}"),
            Self::Http(message) => write!(f, "抽卡接口请求失败：{message}"),
        }
    }
}

impl std::error::Error for ApiError {}

/// 构造单池查询请求体。
pub fn build_request_body(parsed: &ParsedGachaUrl, pool_code: u32) -> GachaRequestBody {
    GachaRequestBody {
        player_id: parsed.player_id.clone(),
        card_pool_type: pool_code,
        server_id: parsed.server_id.clone(),
        language_code: parsed.lang.clone(),
        record_id: parsed.record_id.clone(),
        card_pool_id: String::new(),
    }
}

/// 按角色编号判断国服或国际服域名：大于等于 200000000 走国际服。
pub fn is_international(player_id: &str) -> bool {
    player_id
        .parse::<u64>()
        .map(|value| value >= 200_000_000)
        .unwrap_or(false)
}

pub fn endpoint_for(player_id: &str) -> &'static str {
    if is_international(player_id) {
        ENDPOINT_NET
    } else {
        ENDPOINT_CN
    }
}

#[derive(Debug, Deserialize)]
struct RawEnvelope {
    #[serde(default)]
    code: Option<i64>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    data: Option<Vec<GachaRecord>>,
}

/// 解析单次响应；code 非 0 返回错误，并把记录的卡池字段统一为请求的卡池名。
pub fn parse_response(
    body: &str,
    requested_pool: Option<&str>,
) -> Result<Vec<GachaRecord>, ApiError> {
    let envelope: RawEnvelope =
        serde_json::from_str(body).map_err(|error| ApiError::Json(error.to_string()))?;
    let code = envelope
        .code
        .ok_or_else(|| ApiError::Json("缺少 code 字段".into()))?;
    if code != 0 {
        return Err(ApiError::Api {
            code,
            message: envelope.message.unwrap_or_default(),
        });
    }
    let mut records = envelope.data.unwrap_or_default();
    for record in &mut records {
        normalize_pool_type(record, requested_pool);
    }
    Ok(records)
}

fn normalize_pool_type(record: &mut GachaRecord, requested_pool: Option<&str>) {
    if let Ok(code) = record.card_pool_type.parse::<u32>() {
        if let Some(name) = pool_name(code) {
            record.card_pool_type = name.to_string();
        }
    }
    if let Some(pool) = requested_pool {
        if record.card_pool_type != pool {
            record.card_pool_type = pool.to_string();
        }
    }
}

/// 合并多次查询或分页返回的记录：按 match_key 取各页出现次数的最大值去重，
/// 结果按时间从新到旧排列，同时间保持原顺序。
pub fn merge_record_pages(pages: &[Vec<GachaRecord>]) -> Vec<GachaRecord> {
    let mut target: HashMap<(String, u64, u32, String, u32, String), usize> = HashMap::new();
    for page in pages {
        let mut local: HashMap<(String, u64, u32, String, u32, String), usize> = HashMap::new();
        for record in page {
            *local.entry(record.match_key()).or_insert(0) += 1;
        }
        for (key, count) in local {
            let slot = target.entry(key).or_insert(0);
            if count > *slot {
                *slot = count;
            }
        }
    }

    let mut emitted: HashMap<(String, u64, u32, String, u32, String), usize> = HashMap::new();
    let mut merged = Vec::new();
    for page in pages {
        for record in page {
            let key = record.match_key();
            let seen = emitted.entry(key.clone()).or_insert(0);
            let limit = target.get(&key).copied().unwrap_or(0);
            if *seen < limit {
                *seen += 1;
                merged.push(record.clone());
            }
        }
    }
    merged.sort_by(|a, b| b.time.cmp(&a.time));
    merged
}
