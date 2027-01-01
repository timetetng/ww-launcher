//! 抽卡记录缓存读写与跨来源合并。
//!
//! 本地存储格式与 xwuid 的 gacha_logs.json.gz 对齐：顶层 uid、data_time、
//! 13 个卡池计数以及 data 下的分池记录，记录按时间从新到旧排列。

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};

use super::api::merge_record_pages;
use super::model::{GachaRecord, POOLS, normalize_pool_name, pool_code};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GachaCache {
    #[serde(default)]
    pub uid: String,
    #[serde(default)]
    pub data_time: String,
    #[serde(default)]
    pub data: BTreeMap<String, Vec<GachaRecord>>,
}

impl Default for GachaCache {
    fn default() -> Self {
        let mut data = BTreeMap::new();
        for (_, name) in POOLS {
            data.insert(name.to_string(), Vec::new());
        }
        Self {
            uid: String::new(),
            data_time: String::new(),
            data,
        }
    }
}

impl GachaCache {
    /// 补齐 13 个卡池并按时间从新到旧稳定排序。
    pub fn normalize(&mut self) {
        for (_, name) in POOLS {
            self.data.entry(name.to_string()).or_default();
        }
        for records in self.data.values_mut() {
            records.sort_by(|a, b| b.time.cmp(&a.time));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheError {
    Json(String),
    Io(String),
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(f, "抽卡缓存格式错误：{message}"),
            Self::Io(message) => write!(f, "抽卡缓存读写失败：{message}"),
        }
    }
}

impl std::error::Error for CacheError {}

#[derive(Serialize)]
struct WireCache {
    uid: String,
    data_time: String,
    #[serde(flatten)]
    counts: BTreeMap<String, usize>,
    data: BTreeMap<String, Vec<GachaRecord>>,
}

/// 按 xwuid 存储结构编码为 JSON 字符串。
pub fn encode_cache(cache: &GachaCache) -> Result<String, CacheError> {
    let mut pools: Vec<String> = POOLS.iter().map(|(_, name)| name.to_string()).collect();
    for key in cache.data.keys() {
        if !pools.contains(key) {
            pools.push(key.clone());
        }
    }

    let mut counts = BTreeMap::new();
    let mut data = BTreeMap::new();
    for pool in pools {
        let mut records = cache.data.get(&pool).cloned().unwrap_or_default();
        for record in &mut records {
            if let Some(code) = pool_code(&pool) {
                record.card_pool_type = code.to_string();
            }
        }
        records.sort_by(|a, b| b.time.cmp(&a.time));
        counts.insert(pool.clone(), records.len());
        data.insert(pool, records);
    }

    let wire = WireCache {
        uid: cache.uid.clone(),
        data_time: cache.data_time.clone(),
        counts,
        data,
    };
    serde_json::to_string(&wire).map_err(|error| CacheError::Json(error.to_string()))
}

fn scalar_string(value: Option<&serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::String(text) => Some(text.clone()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// 解析 xwuid 存储结构；isFiller 记录跳过，卡池字段统一成标准池名。
pub fn decode_cache(text: &str) -> Result<GachaCache, CacheError> {
    let root: serde_json::Value =
        serde_json::from_str(text).map_err(|error| CacheError::Json(error.to_string()))?;
    let object = root
        .as_object()
        .ok_or_else(|| CacheError::Json("顶层不是对象".into()))?;

    let mut cache = GachaCache::default();
    cache.uid = scalar_string(object.get("uid")).unwrap_or_default();
    cache.data_time = scalar_string(object.get("data_time")).unwrap_or_default();

    let Some(data_value) = object.get("data") else {
        return Ok(cache);
    };
    let data_object = data_value
        .as_object()
        .ok_or_else(|| CacheError::Json("data 不是对象".into()))?;

    for (key, value) in data_object {
        let items = value
            .as_array()
            .ok_or_else(|| CacheError::Json(format!("data[{key}] 不是数组")))?;
        let canonical = normalize_pool_name(key)
            .map(str::to_string)
            .unwrap_or_else(|| key.clone());
        let target = cache.data.entry(canonical.clone()).or_default();
        for item in items {
            if item
                .get("isFiller")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
            {
                continue;
            }
            let mut record: GachaRecord = serde_json::from_value(item.clone())
                .map_err(|error| CacheError::Json(error.to_string()))?;
            if normalize_pool_name(&canonical).is_some() {
                record.card_pool_type = canonical.clone();
            } else if let Some(name) = normalize_pool_name(&record.card_pool_type) {
                record.card_pool_type = name.to_string();
            }
            target.push(record);
        }
    }

    cache.normalize();
    Ok(cache)
}

/// 按 xwuid 存储结构编码为 gzip 压缩字节。
pub fn encode_cache_gz(cache: &GachaCache) -> Result<Vec<u8>, CacheError> {
    let text = encode_cache(cache)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(text.as_bytes())
        .map_err(|error| CacheError::Io(error.to_string()))?;
    encoder
        .finish()
        .map_err(|error| CacheError::Io(error.to_string()))
}

/// 解析 gzip 压缩的 xwuid 存储数据。
pub fn decode_cache_gz(bytes: &[u8]) -> Result<GachaCache, CacheError> {
    let mut decoder = GzDecoder::new(bytes);
    let mut text = String::new();
    decoder
        .read_to_string(&mut text)
        .map_err(|error| CacheError::Io(error.to_string()))?;
    decode_cache(&text)
}

/// 把单池的新记录并入缓存，重复记录按出现次数取最大去重。
pub fn merge_pool_records(cache: &mut GachaCache, pool: &str, records: &[GachaRecord]) {
    let existing = cache.data.remove(pool).unwrap_or_default();
    let merged = merge_record_pages(&[existing, records.to_vec()]);
    cache.data.insert(pool.to_string(), merged);
}

/// 合并两份缓存中的全部卡池。
pub fn merge_caches(base: &GachaCache, incoming: &GachaCache) -> GachaCache {
    let mut merged = base.clone();
    if merged.uid.is_empty() {
        merged.uid = incoming.uid.clone();
    }
    if incoming.data_time > merged.data_time {
        merged.data_time = incoming.data_time.clone();
    }
    for (pool, records) in &incoming.data {
        merge_pool_records(&mut merged, pool, records);
    }
    merged
}

/// 跨来源合并记录：按 时间+池+资源 去重，已有记录优先，不覆盖。
/// 返回实际新增条数。
pub fn merge_records_preserving_existing(cache: &mut GachaCache, records: &[GachaRecord]) -> usize {
    let mut seen: HashSet<(String, u64, String)> = HashSet::new();
    for (pool, existing) in &cache.data {
        for record in existing {
            seen.insert((pool.clone(), record.resource_id, record.time.clone()));
        }
    }

    let mut added = 0;
    for record in records {
        let pool = normalize_pool_name(&record.card_pool_type)
            .map(str::to_string)
            .unwrap_or_else(|| record.card_pool_type.clone());
        if pool.is_empty() {
            continue;
        }
        let key = (pool.clone(), record.resource_id, record.time.clone());
        if !seen.insert(key) {
            continue;
        }
        let mut stored = record.clone();
        if let Some(name) = normalize_pool_name(&pool) {
            stored.card_pool_type = name.to_string();
        }
        cache.data.entry(pool).or_default().push(stored);
        added += 1;
    }
    if added > 0 {
        cache.normalize();
    }
    added
}

pub fn load_cache(path: &Path) -> Result<GachaCache, CacheError> {
    let bytes = std::fs::read(path).map_err(|error| CacheError::Io(error.to_string()))?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        decode_cache_gz(&bytes)
    } else {
        let text = String::from_utf8(bytes).map_err(|error| CacheError::Io(error.to_string()))?;
        decode_cache(&text)
    }
}

/// 先写同目录临时文件再重命名，避免写入中断留下半截缓存。
/// 路径以 .gz 结尾时写 gzip，否则写普通 JSON。
pub fn save_cache(path: &Path, cache: &GachaCache) -> Result<(), CacheError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| CacheError::Io(error.to_string()))?;
    }
    let is_gz = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("gz"))
        .unwrap_or(false);
    let tmp = path.with_extension(if is_gz { "gz.tmp" } else { "json.tmp" });
    if is_gz {
        let bytes = encode_cache_gz(cache)?;
        std::fs::write(&tmp, bytes).map_err(|error| CacheError::Io(error.to_string()))?;
    } else {
        let text = encode_cache(cache)?;
        std::fs::write(&tmp, text).map_err(|error| CacheError::Io(error.to_string()))?;
    }
    std::fs::rename(&tmp, path).map_err(|error| CacheError::Io(error.to_string()))
}
