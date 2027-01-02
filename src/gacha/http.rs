//! 抽卡接口的薄 HTTP 封装。

use std::collections::BTreeMap;
use std::time::Duration;

use super::api::{ApiError, build_request_body, endpoint_for, parse_response};
use super::model::{GachaRecord, POOLS, pool_name};
use super::url::ParsedGachaUrl;

/// 创建带超时与 User-Agent 的阻塞客户端。
pub fn build_client(timeout: Duration) -> Result<reqwest::blocking::Client, ApiError> {
    reqwest::blocking::Client::builder()
        .timeout(timeout)
        .user_agent(concat!("ww-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| ApiError::Http(error.to_string()))
}

/// 请求单个卡池的记录。
pub fn fetch_pool(
    client: &reqwest::blocking::Client,
    parsed: &ParsedGachaUrl,
    pool_code: u32,
) -> Result<Vec<GachaRecord>, ApiError> {
    fetch_pool_at(client, parsed, pool_code, endpoint_for(&parsed.player_id))
}

/// 向指定接口地址请求单个卡池的记录。
pub fn fetch_pool_at(
    client: &reqwest::blocking::Client,
    parsed: &ParsedGachaUrl,
    pool_code: u32,
    endpoint: &str,
) -> Result<Vec<GachaRecord>, ApiError> {
    let body = build_request_body(parsed, pool_code);
    let response = client
        .post(endpoint)
        .json(&body)
        .send()
        .map_err(|error| ApiError::Http(error.to_string()))?;
    let status = response.status();
    if !status.is_success() {
        return Err(ApiError::Http(format!("HTTP {status}")));
    }
    let text = response
        .text()
        .map_err(|error| ApiError::Http(error.to_string()))?;
    let requested = pool_name(pool_code);
    parse_response(&text, requested)
}

/// 拉取全部 13 个卡池；相邻请求之间等待给定间隔。
pub fn fetch_all_pools(
    client: &reqwest::blocking::Client,
    parsed: &ParsedGachaUrl,
    delay: Duration,
) -> Result<BTreeMap<String, Vec<GachaRecord>>, ApiError> {
    fetch_all_pools_at(client, parsed, delay, endpoint_for(&parsed.player_id))
}

/// 从指定接口地址拉取全部 13 个卡池。
pub fn fetch_all_pools_at(
    client: &reqwest::blocking::Client,
    parsed: &ParsedGachaUrl,
    delay: Duration,
    endpoint: &str,
) -> Result<BTreeMap<String, Vec<GachaRecord>>, ApiError> {
    let mut result = BTreeMap::new();
    for (index, (code, name)) in POOLS.iter().enumerate() {
        if index > 0 && !delay.is_zero() {
            std::thread::sleep(delay);
        }
        let records = fetch_pool_at(client, parsed, *code, endpoint)?;
        result.insert((*name).to_string(), records);
    }
    Ok(result)
}
