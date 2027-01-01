//! 抽卡链接解析。

use std::fmt;

/// 解析抽卡链接所需的参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedGachaUrl {
    pub player_id: String,
    pub record_id: String,
    pub server_id: String,
    pub pool_code: u32,
    pub lang: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlError {
    Missing(&'static str),
    InvalidPlayerId(String),
    InvalidPoolCode(String),
    EmptyUrl,
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(field) => write!(f, "抽卡链接缺少参数 {field}"),
            Self::InvalidPlayerId(value) => write!(f, "player_id 不是数字：{value}"),
            Self::InvalidPoolCode(value) => write!(f, "不支持的 gacha_type：{value}"),
            Self::EmptyUrl => write!(f, "抽卡链接为空"),
        }
    }
}

impl std::error::Error for UrlError {}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' if index + 2 < bytes.len() => {
                match (hex_value(bytes[index + 1]), hex_value(bytes[index + 2])) {
                    (Some(high), Some(low)) => {
                        output.push((high << 4) | low);
                        index += 3;
                    }
                    _ => {
                        output.push(bytes[index]);
                        index += 1;
                    }
                }
            }
            b'+' => {
                output.push(b' ');
                index += 1;
            }
            byte => {
                output.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn query_segment(input: &str) -> &str {
    let trimmed = input.trim();
    if let Some((_, after)) = trimmed.split_once('?') {
        let end = after.find('#').unwrap_or(after.len());
        &after[..end]
    } else if trimmed.contains('=') {
        let end = trimmed.find('#').unwrap_or(trimmed.len());
        &trimmed[..end]
    } else {
        ""
    }
}

fn find_param<'a>(pairs: &'a [(&'a str, &'a str)], names: &[&str]) -> Option<&'a str> {
    for name in names {
        if let Some((_, value)) = pairs.iter().find(|(key, _)| key == name) {
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// 解析抽卡链接，支持完整 URL、仅查询串、带 hash 路由的链接以及去掉空白换行的文本。
pub fn parse_gacha_url(input: &str) -> Result<ParsedGachaUrl, UrlError> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err(UrlError::EmptyUrl);
    }
    let query = query_segment(&compact);
    let pairs: Vec<(String, String)> = query
        .split('&')
        .filter(|part| !part.is_empty())
        .filter_map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            Some((percent_decode(key), percent_decode(value)))
        })
        .collect();
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();

    let player_raw =
        find_param(&borrowed, &["player_id", "playerId"]).ok_or(UrlError::Missing("player_id"))?;
    let record_id =
        find_param(&borrowed, &["record_id", "recordId"]).ok_or(UrlError::Missing("record_id"))?;
    let server_id =
        find_param(&borrowed, &["svr_id", "serverId"]).ok_or(UrlError::Missing("svr_id"))?;
    let pool_raw = find_param(&borrowed, &["gacha_type", "gachaType"])
        .ok_or(UrlError::Missing("gacha_type"))?;
    let lang = find_param(&borrowed, &["lang", "languageCode"]).unwrap_or("zh-Hans");

    if player_raw.is_empty() || !player_raw.chars().all(|c| c.is_ascii_digit()) {
        return Err(UrlError::InvalidPlayerId(player_raw.to_string()));
    }
    let pool_code: u32 = pool_raw
        .parse()
        .map_err(|_| UrlError::InvalidPoolCode(pool_raw.to_string()))?;
    if crate::gacha::model::pool_name(pool_code).is_none() {
        return Err(UrlError::InvalidPoolCode(pool_raw.to_string()));
    }

    Ok(ParsedGachaUrl {
        player_id: player_raw.to_string(),
        record_id: record_id.to_string(),
        server_id: server_id.to_string(),
        pool_code,
        lang: lang.to_string(),
    })
}
