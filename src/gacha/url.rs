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

fn parse_pairs(segment: &str, allow_colon: bool) -> Vec<(String, String)> {
    segment
        .split(['&', ',', ';'])
        .map(|part| part.trim_matches(['{', '}', '?', '#', '"', '\'']))
        .filter(|part| !part.is_empty())
        .filter_map(|part| {
            let (key, value) = part.split_once('=').or_else(|| {
                if allow_colon {
                    part.split_once(':')
                } else {
                    None
                }
            })?;
            let key = key.trim_matches(['{', '}', '"', '\'']);
            let value = value.trim_matches(['{', '}', '"', '\'']);
            Some((percent_decode(key), percent_decode(value)))
        })
        .collect()
}

fn collect_pairs(compact: &str) -> Vec<(String, String)> {
    let query = query_segment(compact);
    let mut pairs = parse_pairs(query, false);
    let known = ["player_id", "playerId", "record_id", "recordId"];
    let missing = known.iter().any(|key| {
        !pairs
            .iter()
            .any(|(pair_key, value)| pair_key == key && !value.is_empty())
    });
    if missing {
        let alternate = if query.is_empty() {
            compact
                .trim_matches(['{', '}', '?', '#'])
                .trim_end_matches('#')
        } else {
            query
        };
        let extra = parse_pairs(alternate, true);
        for (key, value) in extra {
            if !pairs.iter().any(|(existing, _)| existing == &key) {
                pairs.push((key, value));
            }
        }
    }
    pairs
}

const CN_SERVER_ID: &str = "76402e5b20be2c39f095a152090afddc";
const NET_SERVER_ID_DEFAULT: &str = "919752ae5ea09c1ced910dd668a63ffb";

fn server_id_for_uid(uid: u64) -> &'static str {
    if uid < 200_000_000 {
        return CN_SERVER_ID;
    }
    match uid / 100_000_000 {
        5 => "591d6af3a3090d8ea00d8f86cf6d7501",
        6 => "6eb2a235b30d05efd77bedb5cf60999e",
        7 => "86d52186155b148b5c138ceb41be9650",
        8 => "919752ae5ea09c1ced910dd668a63ffb",
        9 => "10cd7254d57e58ae560b15d51e34b4c8",
        _ => NET_SERVER_ID_DEFAULT,
    }
}

/// 解析抽卡链接，支持完整 URL、仅查询串、带 hash 路由的链接、JSON 风格参数文本以及去掉空白换行的文本。
pub fn parse_gacha_url(input: &str) -> Result<ParsedGachaUrl, UrlError> {
    parse_gacha_url_inner(input, None, None)
}

/// 与 parse_gacha_url 相同，但在链接缺少 player_id 时使用给定 UID。
pub fn parse_gacha_url_with_uid(
    input: &str,
    uid: Option<&str>,
) -> Result<ParsedGachaUrl, UrlError> {
    parse_gacha_url_inner(input, uid, None)
}

/// 支持 xwuid 日志片段：缺少 svr_id 时国服 UID 回退到国服服务器标识，缺少 gacha_type 时按 1 处理。
pub fn parse_gacha_url_with_context(
    input: &str,
    uid: Option<&str>,
    last_server_id: Option<&str>,
) -> Result<ParsedGachaUrl, UrlError> {
    parse_gacha_url_inner(input, uid, last_server_id)
}

fn parse_gacha_url_inner(
    input: &str,
    fallback_uid: Option<&str>,
    last_server_id: Option<&str>,
) -> Result<ParsedGachaUrl, UrlError> {
    let compact: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
        .collect();
    if compact.is_empty() {
        return Err(UrlError::EmptyUrl);
    }
    let bare_record_id = !compact.contains(['=', ':', '/'])
        && compact.len() == 32
        && compact.chars().all(|c| c.is_ascii_alphanumeric());
    let pairs = if bare_record_id {
        Vec::new()
    } else {
        collect_pairs(&compact)
    };
    let borrowed: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(key, value)| (key.as_str(), value.as_str()))
        .collect();

    let fallback = fallback_uid.filter(|uid| !uid.is_empty());
    let lenient = fallback.is_some()
        || last_server_id.is_some()
        || find_param(&borrowed, &["player_id", "playerId"]).is_some();
    let player_raw = find_param(&borrowed, &["player_id", "playerId"])
        .or(fallback)
        .ok_or(UrlError::Missing("player_id"))?;
    let record_id = if bare_record_id {
        compact.as_str()
    } else {
        find_param(&borrowed, &["record_id", "recordId"]).ok_or(UrlError::Missing("record_id"))?
    };
    let server_id = match find_param(&borrowed, &["svr_id", "serverId"]) {
        Some(value) => value,
        None => last_server_id
            .filter(|value| !value.is_empty())
            .or_else(|| {
                let uid: u64 = player_raw.parse().ok()?;
                Some(server_id_for_uid(uid))
            })
            .ok_or(UrlError::Missing("svr_id"))?,
    };
    let pool_raw = match find_param(&borrowed, &["gacha_type", "gachaType"]) {
        Some(value) => value,
        None if lenient => "1",
        None => return Err(UrlError::Missing("gacha_type")),
    };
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
