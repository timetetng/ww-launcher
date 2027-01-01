//! 抽卡记录缓存读写与跨来源合并。

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::api::merge_record_pages;
use super::model::{GachaRecord, pool_name};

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
        for (_, name) in super::model::POOLS {
            data.insert(name.to_string(), Vec::new());
        }
        Self {
            uid: String::new(),
            data_time: String::new(),
            data,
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

pub fn encode_cache(cache: &GachaCache) -> Result<String, CacheError> {
    serde_json::to_string(cache).map_err(|error| CacheError::Json(error.to_string()))
}

pub fn decode_cache(text: &str) -> Result<GachaCache, CacheError> {
    let mut cache: GachaCache =
        serde_json::from_str(text).map_err(|error| CacheError::Json(error.to_string()))?;
    for records in cache.data.values_mut() {
        for record in records.iter_mut() {
            if let Ok(code) = record.card_pool_type.parse::<u32>() {
                if let Some(name) = pool_name(code) {
                    record.card_pool_type = name.to_string();
                }
            }
        }
    }
    Ok(cache)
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

pub fn load_cache(path: &Path) -> Result<GachaCache, CacheError> {
    let text = std::fs::read_to_string(path).map_err(|error| CacheError::Io(error.to_string()))?;
    decode_cache(&text)
}

/// 先写同目录临时文件再重命名，避免写入中断留下半截缓存。
pub fn save_cache(path: &Path, cache: &GachaCache) -> Result<(), CacheError> {
    let text = encode_cache(cache)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| CacheError::Io(error.to_string()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|error| CacheError::Io(error.to_string()))?;
    std::fs::rename(&tmp, path).map_err(|error| CacheError::Io(error.to_string()))
}
