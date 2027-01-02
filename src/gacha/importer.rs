//! 第三方抽卡记录导入：xwuid 导出 JSON/压缩包、小黑盒与鸣潮工坊。

use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use serde_json::Value;

use super::cache::{GachaCache, merge_records_preserving_existing};
use super::model::{GachaRecord, normalize_pool_name, pool_code};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    Json(String),
    Invalid(String),
    Unsupported(String),
    Archive(String),
    UidMismatch { expected: String, got: String },
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(message) => write!(f, "抽卡记录不是有效 JSON：{message}"),
            Self::Invalid(message) => write!(f, "抽卡记录格式错误：{message}"),
            Self::Unsupported(message) => write!(f, "不支持的导入格式：{message}"),
            Self::Archive(message) => write!(f, "压缩包解析失败：{message}"),
            Self::UidMismatch { expected, got } => {
                write!(f, "导入文件的 UID {got} 与本地 UID {expected} 不一致")
            }
        }
    }
}

impl std::error::Error for ImportError {}

/// 自动识别出的导入来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Xwuid,
    Xhh,
    Mcgf,
}

impl ImportFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xwuid => "xwuid",
            Self::Xhh => "xhh",
            Self::Mcgf => "mcgf",
        }
    }
}

/// 导入解析结果：记录可能只包含五星，由调用方合并进缓存。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportedData {
    pub uid: Option<String>,
    pub records: Vec<GachaRecord>,
}

impl ImportedData {
    fn normalize(&mut self) {
        self.records.sort_by(|a, b| b.time.cmp(&a.time));
    }
}

fn scalar_string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            }
        }
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn value_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number
            .as_u64()
            .or_else(|| number.as_i64().filter(|v| *v >= 0).map(|v| v as u64))
            .or_else(|| number.as_f64().filter(|v| *v >= 0.0).map(|v| v as u64)),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn value_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .or_else(|| number.as_u64().and_then(|v| i64::try_from(v).ok())),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn valid_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 19 {
        return false;
    }
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b' '
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return false;
    }
    let parts = [
        &text[0..4],
        &text[5..7],
        &text[8..10],
        &text[11..13],
        &text[14..16],
        &text[17..19],
    ];
    let mut numbers = [0u32; 6];
    for (slot, part) in numbers.iter_mut().zip(parts) {
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return false;
        }
        let Ok(parsed) = part.parse::<u32>() else {
            return false;
        };
        *slot = parsed;
    }
    let [_, month, day, hour, minute, second] = numbers;
    (1..=12).contains(&month) && (1..=31).contains(&day) && hour < 24 && minute < 60 && second < 60
}

fn validate_draw_total(value: Option<&Value>, source: &str, name: &str) -> Result<(), ImportError> {
    let Some(value) = value else {
        return Ok(());
    };
    if value.is_boolean() {
        return Err(ImportError::Invalid(format!(
            "{source}五星[{name}]的抽数格式异常"
        )));
    }
    let parsed = match value {
        Value::Number(number) => number.as_i64(),
        Value::String(text) => text.trim().parse::<i64>().ok(),
        _ => None,
    };
    let Some(draw_total) = parsed else {
        return Err(ImportError::Invalid(format!(
            "{source}五星[{name}]的抽数格式异常"
        )));
    };
    if draw_total < 1 {
        return Err(ImportError::Invalid(format!(
            "{source}五星[{name}]抽数为{draw_total}，不足1抽"
        )));
    }
    Ok(())
}

fn canonical_pool(raw: &str) -> Option<&'static str> {
    normalize_pool_name(raw)
}

/// 解析 xwuid/WutheringWavesUID 导出的 JSON 文本。
/// 同时接受 xwuid 本地存储的 data 结构与 Waves-Plugin 导出。
pub fn import_xwuid_json(text: &str) -> Result<ImportedData, ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    let root: Value =
        serde_json::from_str(text).map_err(|error| ImportError::Json(error.to_string()))?;
    let object = root
        .as_object()
        .ok_or_else(|| ImportError::Json("顶层不是对象".into()))?;

    if let Some(list) = object.get("list") {
        let list = list
            .as_array()
            .ok_or_else(|| ImportError::Invalid("list 不是数组".into()))?;
        let info = object.get("info").and_then(Value::as_object);
        let app = info
            .and_then(|map| map.get("export_app"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let uid = info
            .and_then(|map| map.get("uid"))
            .and_then(|value| scalar_string(Some(value)))
            .or_else(|| scalar_string(object.get("uid")));
        let waves_plugin =
            app == "Waves-Plugin" || list.iter().any(|item| item.get("gacha_type").is_some());
        let mut data = ImportedData {
            uid,
            records: Vec::new(),
        };
        for item in list {
            let parsed = if waves_plugin {
                parse_waves_plugin_item(item)?
            } else {
                parse_xwuid_item(item, None)?
            };
            if let Some(record) = parsed {
                data.records.push(record);
            }
        }
        data.normalize();
        return Ok(data);
    }

    if let Some(data_value) = object.get("data") {
        let data_object = data_value
            .as_object()
            .ok_or_else(|| ImportError::Invalid("data 不是对象".into()))?;
        let mut data = ImportedData {
            uid: scalar_string(object.get("uid")),
            records: Vec::new(),
        };
        for (pool_key, items) in data_object {
            let items = items
                .as_array()
                .ok_or_else(|| ImportError::Invalid(format!("data[{pool_key}] 不是数组")))?;
            for item in items {
                if let Some(record) = parse_xwuid_item(item, Some(pool_key))? {
                    data.records.push(record);
                }
            }
        }
        data.normalize();
        return Ok(data);
    }

    Err(ImportError::Unsupported(
        "缺少 info/list 或 data 字段".into(),
    ))
}

fn parse_xwuid_item(
    item: &Value,
    default_pool: Option<&str>,
) -> Result<Option<GachaRecord>, ImportError> {
    let object = item
        .as_object()
        .ok_or_else(|| ImportError::Invalid("记录不是对象".into()))?;
    if object
        .get("isFiller")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Ok(None);
    }
    let pool_raw =
        scalar_string(object.get("cardPoolType")).or_else(|| default_pool.map(str::to_string));
    let Some(pool_raw) = pool_raw else {
        return Ok(None);
    };
    let Some(pool) = canonical_pool(&pool_raw) else {
        return Ok(None);
    };
    let resource_id = object
        .get("resourceId")
        .and_then(value_u64)
        .ok_or_else(|| ImportError::Invalid("记录缺少 resourceId".into()))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let time = object
        .get("time")
        .and_then(Value::as_str)
        .ok_or_else(|| ImportError::Invalid("记录缺少 time".into()))?
        .to_string();
    if !valid_time(&time) {
        return Err(ImportError::Invalid(format!("时间格式异常：{time}")));
    }
    let quality_level = object.get("qualityLevel").and_then(value_u64).unwrap_or(1) as u32;
    let resource_type = object
        .get("resourceType")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let count = object.get("count").and_then(value_u64).unwrap_or(1) as u32;
    let history_gap_before = object
        .get("historyGapBefore")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Some(GachaRecord {
        card_pool_type: pool.to_string(),
        resource_id,
        quality_level,
        resource_type,
        name,
        count,
        time,
        history_gap_before,
    }))
}

fn parse_waves_plugin_item(item: &Value) -> Result<Option<GachaRecord>, ImportError> {
    let object = item
        .as_object()
        .ok_or_else(|| ImportError::Invalid("记录不是对象".into()))?;
    let pool_raw = object
        .get("gacha_type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let Some(pool) = canonical_pool(pool_raw) else {
        return Ok(None);
    };
    let resource_id = object
        .get("item_id")
        .and_then(value_u64)
        .ok_or_else(|| ImportError::Invalid("记录缺少 item_id".into()))?;
    let name = object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let time = object
        .get("time")
        .and_then(Value::as_str)
        .ok_or_else(|| ImportError::Invalid("记录缺少 time".into()))?
        .to_string();
    if !valid_time(&time) {
        return Err(ImportError::Invalid(format!("时间格式异常：{time}")));
    }
    let quality_level = object.get("rank_type").and_then(value_u64).unwrap_or(1) as u32;
    let resource_type = object
        .get("item_type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let count = object.get("count").and_then(value_u64).unwrap_or(1) as u32;
    Ok(Some(GachaRecord {
        card_pool_type: pool.to_string(),
        resource_id,
        quality_level,
        resource_type,
        name,
        count,
        time,
        history_gap_before: false,
    }))
}

/// 从 JSON、gzip 或 zip 压缩包读取 xwuid 导出记录。
pub fn import_xwuid_bytes(bytes: &[u8]) -> Result<ImportedData, ImportError> {
    if bytes.is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = GzDecoder::new(bytes);
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .map_err(|error| ImportError::Archive(error.to_string()))?;
        return import_xwuid_json(&text);
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return import_xwuid_zip(bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|error| ImportError::Json(error.to_string()))?;
    import_xwuid_json(text)
}

fn import_xwuid_zip(bytes: &[u8]) -> Result<ImportedData, ImportError> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|error| ImportError::Archive(error.to_string()))?;
    let mut last_error = None;
    for index in 0..archive.len() {
        let mut entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(error) => {
                last_error = Some(ImportError::Archive(error.to_string()));
                continue;
            }
        };
        if entry.is_dir() {
            continue;
        }
        let mut content = Vec::new();
        if let Err(error) = entry.read_to_end(&mut content) {
            last_error = Some(ImportError::Archive(error.to_string()));
            continue;
        }
        match import_xwuid_bytes(&content) {
            Ok(data) => return Ok(data),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| ImportError::Archive("压缩包内没有记录文件".into())))
}

const XHH_POOL_MAP: [(&str, &str); 7] = [
    ("限定池", "角色精准调谐"),
    ("专武池", "武器精准调谐"),
    ("常驻池", "角色调谐（常驻池）"),
    ("武器池", "武器调谐（常驻池）"),
    ("新手池", "新手调谐"),
    ("联动角色池", "角色联动唤取"),
    ("联动武器池", "武器联动唤取"),
];

const XHH_CURRENT_PITY_IDX: i64 = i64::MAX;

fn xhh_pool_name(pool_type: &str) -> Option<&'static str> {
    if let Some((_, name)) = XHH_POOL_MAP.iter().find(|(key, _)| *key == pool_type) {
        return Some(name);
    }
    if let Some(name) = normalize_pool_name(pool_type) {
        return Some(name);
    }
    let with_suffix = format!("{pool_type}唤取");
    normalize_pool_name(&with_suffix)
}

fn format_timestamp(timestamp: i64) -> Result<String, ImportError> {
    let utc = time::OffsetDateTime::from_unix_timestamp(timestamp)
        .map_err(|_| ImportError::Invalid(format!("时间戳异常：{timestamp}")))?;
    let offset = time::UtcOffset::local_offset_at(utc).unwrap_or(time::UtcOffset::UTC);
    let local = utc.to_offset(offset);
    Ok(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    ))
}

fn xhh_resource_type(rid: u64, provided: Option<&str>) -> String {
    if let Some(value) = provided.filter(|value| !value.is_empty()) {
        return value.to_string();
    }
    if rid.to_string().starts_with("21") {
        "武器".to_string()
    } else {
        "角色".to_string()
    }
}

/// 解析小黑盒抽卡分析 JSON；name_to_id 提供五星名称到游戏资源编号的映射。
pub fn import_xhh_json(
    text: &str,
    name_to_id: &HashMap<String, u64>,
) -> Result<ImportedData, ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    let root: Value =
        serde_json::from_str(text).map_err(|error| ImportError::Json(error.to_string()))?;
    let root_object = root
        .as_object()
        .ok_or_else(|| ImportError::Json("顶层不是对象".into()))?;
    let payload = root_object
        .get("result")
        .and_then(Value::as_object)
        .filter(|map| map.contains_key("gacha_record") || map.contains_key("user_info"))
        .unwrap_or(root_object);

    let uid = payload
        .get("user_info")
        .and_then(Value::as_object)
        .and_then(|map| map.get("uid"))
        .and_then(|value| scalar_string(Some(value)))
        .or_else(|| scalar_string(payload.get("uid")));

    let pools = payload
        .get("gacha_record")
        .and_then(Value::as_array)
        .ok_or_else(|| ImportError::Invalid("缺少 gacha_record 数组".into()))?;
    let mut data = ImportedData {
        uid,
        records: Vec::new(),
    };

    for pool in pools {
        let pool_object = pool
            .as_object()
            .ok_or_else(|| ImportError::Invalid("小黑盒卡池记录格式异常".into()))?;
        let pool_type = pool_object
            .get("pool_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(pool_name) = xhh_pool_name(pool_type) else {
            continue;
        };
        let records = pool_object
            .get("records")
            .and_then(Value::as_array)
            .ok_or_else(|| ImportError::Invalid(format!("小黑盒卡池[{pool_type}]记录格式异常")))?;
        for record in records {
            let record_object = record
                .as_object()
                .ok_or_else(|| ImportError::Invalid("小黑盒五星记录格式异常".into()))?;
            let idx = record_object.get("idx").and_then(value_i64);
            let name = record_object
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if idx == Some(XHH_CURRENT_PITY_IDX) {
                continue;
            }
            if name.is_empty() {
                return Err(ImportError::Invalid(format!(
                    "小黑盒卡池[{pool_type}]五星记录缺少名称"
                )));
            }
            let timestamp = record_object
                .get("timestamp")
                .and_then(value_i64)
                .ok_or_else(|| ImportError::Invalid(format!("小黑盒五星[{name}]的时间格式异常")))?;
            let time = format_timestamp(timestamp)?;
            validate_draw_total(record_object.get("diff"), "小黑盒", &name)?;
            let rid = record_object
                .get("resourceId")
                .or_else(|| record_object.get("item_id"))
                .and_then(value_u64)
                .or_else(|| name_to_id.get(&name).copied())
                .ok_or_else(|| ImportError::Invalid(format!("小黑盒五星[{name}]缺少资源映射")))?;
            let resource_type = xhh_resource_type(
                rid,
                record_object.get("resourceType").and_then(Value::as_str),
            );
            data.records.push(GachaRecord {
                card_pool_type: pool_name.to_string(),
                resource_id: rid,
                quality_level: 5,
                resource_type,
                name,
                count: 1,
                time,
                history_gap_before: false,
            });
        }
    }
    data.normalize();
    Ok(data)
}

/// 解析鸣潮工坊抽卡分析 JSON（只包含五星记录）。
pub fn import_mcgf_json(text: &str) -> Result<ImportedData, ImportError> {
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    let root: Value =
        serde_json::from_str(text).map_err(|error| ImportError::Json(error.to_string()))?;
    let root_object = root
        .as_object()
        .ok_or_else(|| ImportError::Json("顶层不是对象".into()))?;
    let data_object = root_object
        .get("data")
        .and_then(Value::as_object)
        .unwrap_or(root_object);

    let uid = data_object
        .get("uid")
        .and_then(|value| scalar_string(Some(value)))
        .or_else(|| scalar_string(root_object.get("uid")));

    let analysis = data_object
        .get("card_analysis_json")
        .or_else(|| root_object.get("card_analysis_json"));
    let mut data = ImportedData {
        uid,
        records: Vec::new(),
    };
    let Some(analysis) = analysis else {
        return Ok(data);
    };
    let analysis_object = analysis
        .as_object()
        .ok_or_else(|| ImportError::Invalid("card_analysis_json 格式异常".into()))?;

    for (_, section) in analysis_object {
        let Some(section_object) = section.as_object() else {
            continue;
        };
        let Some(cards) = section_object.get("five_cards").and_then(Value::as_array) else {
            continue;
        };
        for card in cards {
            let card_object = card
                .as_object()
                .ok_or_else(|| ImportError::Invalid("工坊五星记录格式异常".into()))?;
            let name = card_object
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if name.is_empty() {
                return Err(ImportError::Invalid(
                    "工坊五星记录缺少名称，无法安全导入".into(),
                ));
            }
            let pool_raw = card_object
                .get("cardPoolType")
                .and_then(|value| scalar_string(Some(value)))
                .unwrap_or_default();
            let Some(pool) = canonical_pool(&pool_raw) else {
                continue;
            };
            let time = card_object
                .get("time")
                .and_then(Value::as_str)
                .ok_or_else(|| ImportError::Invalid(format!("工坊五星[{name}]缺少时间")))?
                .to_string();
            if !valid_time(&time) {
                return Err(ImportError::Invalid(format!(
                    "工坊五星[{name}]的时间格式异常"
                )));
            }
            let resource_id = card_object
                .get("resourceId")
                .or_else(|| card_object.get("item_id"))
                .and_then(value_u64)
                .ok_or_else(|| {
                    ImportError::Invalid(format!("工坊五星[{name}]缺少资源ID，无法安全导入"))
                })?;
            validate_draw_total(card_object.get("draw_total"), "工坊", &name)?;
            let resource_type = card_object
                .get("resourceType")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    if resource_id.to_string().starts_with("21") {
                        "武器".to_string()
                    } else {
                        "角色".to_string()
                    }
                });
            data.records.push(GachaRecord {
                card_pool_type: pool.to_string(),
                resource_id,
                quality_level: 5,
                resource_type,
                name,
                count: 1,
                time,
                history_gap_before: false,
            });
        }
    }

    // 国际服存在全频调谐时，角色精准调谐里的角色记录归入角色常驻池。
    if data
        .records
        .iter()
        .any(|record| pool_code(&record.card_pool_type) == Some(4))
    {
        if let Some(permanent) = normalize_pool_name("角色调谐（常驻池）") {
            for record in &mut data.records {
                if pool_code(&record.card_pool_type) == Some(2) && record.resource_type == "角色"
                {
                    record.card_pool_type = permanent.to_string();
                }
            }
        }
    }

    data.normalize();
    Ok(data)
}

fn name_to_id_map() -> &'static HashMap<String, u64> {
    static MAP: OnceLock<HashMap<String, u64>> = OnceLock::new();
    MAP.get_or_init(|| {
        let raw: HashMap<String, String> =
            serde_json::from_str(include_str!("name_ids.json")).unwrap_or_default();
        let mut map = HashMap::new();
        for (id, name) in raw {
            if let Ok(id) = id.parse::<u64>() {
                map.insert(name, id);
            }
        }
        map
    })
}

fn is_mcgf_document(root: &Value) -> bool {
    let object = match root.as_object() {
        Some(object) => object,
        None => return false,
    };
    if object.contains_key("card_analysis_json") {
        return true;
    }
    object
        .get("data")
        .and_then(Value::as_object)
        .is_some_and(|data| data.contains_key("card_analysis_json"))
}

fn is_xhh_document(root: &Value) -> bool {
    let object = match root.as_object() {
        Some(object) => object,
        None => return false,
    };
    if object.contains_key("gacha_record") {
        return true;
    }
    object
        .get("result")
        .and_then(Value::as_object)
        .is_some_and(|result| result.contains_key("gacha_record"))
}

fn import_json_auto(text: &str) -> Result<(ImportFormat, ImportedData), ImportError> {
    let trimmed = text.trim_start_matches('\u{feff}');
    if trimmed.trim().is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    let root: Value =
        serde_json::from_str(trimmed).map_err(|error| ImportError::Json(error.to_string()))?;
    if !root.is_object() {
        return Err(ImportError::Json("顶层不是对象".into()));
    }
    if is_mcgf_document(&root) {
        return Ok((ImportFormat::Mcgf, import_mcgf_json(trimmed)?));
    }
    if is_xhh_document(&root) {
        return Ok((
            ImportFormat::Xhh,
            import_xhh_json(trimmed, name_to_id_map())?,
        ));
    }
    Ok((ImportFormat::Xwuid, import_xwuid_json(trimmed)?))
}

fn import_zip_auto(bytes: &[u8]) -> Result<(ImportFormat, ImportedData), ImportError> {
    let cursor = std::io::Cursor::new(bytes);
    let mut archive =
        zip::ZipArchive::new(cursor).map_err(|error| ImportError::Archive(error.to_string()))?;
    let mut last_error = None;
    for index in 0..archive.len() {
        let mut entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(error) => {
                last_error = Some(ImportError::Archive(error.to_string()));
                continue;
            }
        };
        if entry.is_dir() {
            continue;
        }
        let mut content = Vec::new();
        if let Err(error) = entry.read_to_end(&mut content) {
            last_error = Some(ImportError::Archive(error.to_string()));
            continue;
        }
        match import_bytes_detect(&content) {
            Ok(data) => return Ok(data),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or_else(|| ImportError::Archive("压缩包内没有记录文件".into())))
}

/// 自动识别 xwuid、小黑盒、鸣潮工坊的 JSON、gzip 与 zip 导入内容。
pub fn import_bytes_detect(bytes: &[u8]) -> Result<(ImportFormat, ImportedData), ImportError> {
    if bytes.is_empty() {
        return Err(ImportError::Json("内容为空".into()));
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let mut decoder = GzDecoder::new(bytes);
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .map_err(|error| ImportError::Archive(error.to_string()))?;
        return import_json_auto(&text);
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return import_zip_auto(bytes);
    }
    let text = std::str::from_utf8(bytes).map_err(|error| ImportError::Json(error.to_string()))?;
    import_json_auto(text)
}

/// 将导入结果合并进本地缓存；UID 冲突时报错，已有记录优先。
pub fn apply_import(cache: &mut GachaCache, imported: &ImportedData) -> Result<usize, ImportError> {
    if let Some(uid) = imported.uid.as_deref().filter(|uid| !uid.is_empty()) {
        if !cache.uid.is_empty() && cache.uid != uid {
            return Err(ImportError::UidMismatch {
                expected: cache.uid.clone(),
                got: uid.to_string(),
            });
        }
        if cache.uid.is_empty() {
            cache.uid = uid.to_string();
        }
    }
    Ok(merge_records_preserving_existing(cache, &imported.records))
}
