//! 抽卡记录的文件导入、URL 拉取、缓存合并与同步状态记录。

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, UtcOffset};

use super::api::{ApiError, endpoint_for};
use super::cache::{CacheError, GachaCache, load_cache, merge_pool_records, save_cache};
use super::http::{build_client, fetch_all_pools_at};
use super::importer::{ImportError, ImportFormat, apply_import, import_bytes_detect};
use super::model::normalize_pool_name;
use super::url::{UrlError, parse_gacha_url_with_context};

/// 两次抽卡接口请求之间的默认间隔。
pub const DEFAULT_REQUEST_DELAY: Duration = Duration::from_millis(120);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const ENDPOINT_ENV: &str = "WW_LAUNCHER_GACHA_ENDPOINT";
const SAME_URL_COOLDOWN_SECS: i64 = 180;

#[derive(Debug)]
pub enum GachaError {
    Io(String),
    Url(UrlError),
    Api(ApiError),
    Cache(CacheError),
    Import(ImportError),
    UidMismatch { expected: String, got: String },
}

impl fmt::Display for GachaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "抽卡记录读写失败：{message}"),
            Self::Url(error) => write!(f, "{error}"),
            Self::Api(error) => write!(f, "{error}"),
            Self::Cache(error) => write!(f, "{error}"),
            Self::Import(error) => write!(f, "{error}"),
            Self::UidMismatch { expected, got } => {
                write!(f, "抽卡链接的 UID {got} 与本地 UID {expected} 不一致")
            }
        }
    }
}

impl std::error::Error for GachaError {}

impl From<UrlError> for GachaError {
    fn from(error: UrlError) -> Self {
        Self::Url(error)
    }
}

impl From<ApiError> for GachaError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl From<CacheError> for GachaError {
    fn from(error: CacheError) -> Self {
        Self::Cache(error)
    }
}

impl From<ImportError> for GachaError {
    fn from(error: ImportError) -> Self {
        Self::Import(error)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportOutcome {
    pub format: ImportFormat,
    pub uid: String,
    pub added: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncOutcome {
    pub uid: String,
    pub added: usize,
    pub total: usize,
    pub pools_with_records: usize,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct SyncState {
    #[serde(default)]
    last_url_hash: String,
    #[serde(default)]
    uid: String,
    #[serde(default)]
    last_server_id: String,
    #[serde(default)]
    last_sync_at: i64,
}

pub fn sync_state_path(cache_path: &Path) -> PathBuf {
    cache_path.with_file_name("sync_state.json")
}

/// 抽卡缓存的默认路径。
pub fn default_cache_path() -> PathBuf {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        });
    data_home
        .join("ww-launcher")
        .join("gacha")
        .join("gacha_logs.json.gz")
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn read_sync_state(cache_path: &Path) -> Option<SyncState> {
    let text = std::fs::read_to_string(sync_state_path(cache_path)).ok()?;
    serde_json::from_str(&text).ok()
}

fn total_records(cache: &GachaCache) -> usize {
    cache.data.values().map(Vec::len).sum()
}

fn timestamp_now() -> String {
    let utc = OffsetDateTime::now_utc();
    let offset = UtcOffset::local_offset_at(utc).unwrap_or(UtcOffset::UTC);
    let local = utc.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

fn url_fingerprint(url: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in url
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '"' && *c != '\'')
    {
        let mut buffer = [0u8; 4];
        for part in byte.encode_utf8(&mut buffer).as_bytes() {
            hash ^= u64::from(*part);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    format!("{hash:016x}")
}

fn load_or_default(path: &Path) -> Result<GachaCache, GachaError> {
    if path.exists() {
        Ok(load_cache(path)?)
    } else {
        Ok(GachaCache::default())
    }
}

/// 读取并自动识别导入文件，把记录合并进缓存。
pub fn import_file(file_path: &Path, cache_path: &Path) -> Result<ImportOutcome, GachaError> {
    let bytes = std::fs::read(file_path)
        .map_err(|error| GachaError::Io(format!("{}：{error}", file_path.display())))?;
    let (format, imported) = import_bytes_detect(&bytes)?;
    let mut cache = load_or_default(cache_path)?;
    let added = apply_import(&mut cache, &imported)?;
    save_cache(cache_path, &cache)?;
    Ok(ImportOutcome {
        format,
        uid: cache.uid.clone(),
        added,
        total: total_records(&cache),
    })
}

fn apply_pools(
    cache: &mut GachaCache,
    player_id: &str,
    pools: &std::collections::BTreeMap<String, Vec<super::model::GachaRecord>>,
) -> Result<(usize, usize), GachaError> {
    if !cache.uid.is_empty() && cache.uid != player_id {
        return Err(GachaError::UidMismatch {
            expected: cache.uid.clone(),
            got: player_id.to_string(),
        });
    }
    let before = total_records(cache);
    let mut pools_with_records = 0;
    for (pool, records) in pools {
        let pool_name = normalize_pool_name(pool).unwrap_or(pool.as_str());
        if !records.is_empty() {
            pools_with_records += 1;
        }
        merge_pool_records(cache, pool_name, records);
    }
    cache.uid = player_id.to_string();
    cache.normalize();
    cache.data_time = timestamp_now();
    let after = total_records(cache);
    Ok((after - before, pools_with_records))
}

fn write_sync_state(
    cache_path: &Path,
    url: &str,
    uid: &str,
    server_id: &str,
) -> Result<(), GachaError> {
    let path = sync_state_path(cache_path);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| GachaError::Io(error.to_string()))?;
    }
    let state = SyncState {
        last_url_hash: url_fingerprint(url),
        uid: uid.to_string(),
        last_server_id: server_id.to_string(),
        last_sync_at: unix_now(),
    };
    let text = serde_json::to_string(&state).map_err(|error| GachaError::Io(error.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|error| GachaError::Io(error.to_string()))?;
    std::fs::rename(&tmp, &path).map_err(|error| GachaError::Io(error.to_string()))
}

pub(crate) fn sync_url_to(
    cache_path: &Path,
    url: &str,
    endpoint_override: Option<&str>,
    delay: Duration,
) -> Result<SyncOutcome, GachaError> {
    let mut cache = load_or_default(cache_path)?;
    let state = read_sync_state(cache_path).unwrap_or_default();
    let fallback_uid = (!cache.uid.is_empty()).then_some(cache.uid.as_str());
    let last_server_id =
        (!state.last_server_id.is_empty()).then_some(state.last_server_id.as_str());
    let parsed = parse_gacha_url_with_context(url, fallback_uid, last_server_id)?;
    if !cache.uid.is_empty() && cache.uid != parsed.player_id {
        return Err(GachaError::UidMismatch {
            expected: cache.uid.clone(),
            got: parsed.player_id.clone(),
        });
    }
    let endpoint = endpoint_override
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var(ENDPOINT_ENV)
                .ok()
                .filter(|value| !value.trim().is_empty())
        })
        .unwrap_or_else(|| endpoint_for(&parsed.player_id).to_string());
    let client = build_client(REQUEST_TIMEOUT)?;
    let pools = fetch_all_pools_at(&client, &parsed, delay, &endpoint)?;
    cache = load_or_default(cache_path)?;
    let (added, pools_with_records) = apply_pools(&mut cache, &parsed.player_id, &pools)?;
    save_cache(cache_path, &cache)?;
    write_sync_state(cache_path, url, &parsed.player_id, &parsed.server_id)?;
    Ok(SyncOutcome {
        uid: parsed.player_id,
        added,
        total: total_records(&cache),
        pools_with_records,
    })
}

/// 用抽卡链接拉取全部卡池并合并进缓存。
pub fn sync_url(cache_path: &Path, url: &str) -> Result<SyncOutcome, GachaError> {
    sync_url_to(cache_path, url, None, DEFAULT_REQUEST_DELAY)
}

pub(crate) fn sync_url_if_new_to(
    cache_path: &Path,
    url: &str,
    endpoint_override: Option<&str>,
    delay: Duration,
) -> Result<Option<SyncOutcome>, GachaError> {
    if cache_path.exists()
        && let Some(state) = read_sync_state(cache_path)
        && state.last_url_hash == url_fingerprint(url)
        && unix_now() - state.last_sync_at < SAME_URL_COOLDOWN_SECS
    {
        return Ok(None);
    }
    sync_url_to(cache_path, url, endpoint_override, delay).map(Some)
}

/// 仅当链接与上次成功同步的链接不同（或缓存不存在、超过冷却时间）时拉取。
pub fn sync_url_if_new(cache_path: &Path, url: &str) -> Result<Option<SyncOutcome>, GachaError> {
    sync_url_if_new_to(cache_path, url, None, DEFAULT_REQUEST_DELAY)
}
