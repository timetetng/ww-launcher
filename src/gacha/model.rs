//! 抽卡记录数据结构、卡池映射与常驻五星名单。

use serde::{Deserialize, Deserializer, Serialize};

/// 13 个卡池的类型编号与名称，按接口 cardPoolType 顺序排列。
pub const POOLS: [(u32, &str); 13] = [
    (1, "角色精准调谐"),
    (2, "武器精准调谐"),
    (3, "角色调谐（常驻池）"),
    (4, "武器调谐（常驻池）"),
    (5, "新手调谐"),
    (6, "新手自选唤取"),
    (7, "新手自选唤取（感恩定向唤取）"),
    (8, "角色新旅唤取"),
    (9, "武器新旅唤取"),
    (10, "角色联动唤取"),
    (11, "武器联动唤取"),
    (12, "角色忆旅唤取"),
    (13, "武器忆旅唤取"),
];

/// 常驻卡池五星角色与武器名称。
pub const PERMANENT_NAMES: [&str; 22] = [
    "凌阳",
    "安可",
    "卡卡罗",
    "鉴心",
    "维里奈",
    "漂泊者",
    "漂泊者·衍射",
    "漂泊者·湮灭",
    "漂泊者·气动",
    "漂泊者·热熔",
    "漂泊者·冷凝",
    "漂泊者·导电",
    "千古洑流",
    "停驻之烟",
    "擎渊怒涛",
    "漪澜浮录",
    "浩境粼光",
    "镭射切变",
    "源能机锋",
    "相位涟漪",
    "脉冲协臂",
    "玻色星仪",
];

/// 常驻五星角色资源编号。
pub const PERMANENT_IDS: [u64; 5] = [1104, 1203, 1301, 1405, 1503];

/// 限定卡池：参与 UP 与歪率统计。
pub const LIMITED_POOLS: [&str; 8] = [
    "角色精准调谐",
    "武器精准调谐",
    "角色新旅唤取",
    "武器新旅唤取",
    "角色联动唤取",
    "武器联动唤取",
    "角色忆旅唤取",
    "武器忆旅唤取",
];

/// 角色限定卡池：存在 50/50 与歪后大保底。
pub const CHARACTER_LIMITED_POOLS: [&str; 4] = [
    "角色精准调谐",
    "角色新旅唤取",
    "角色联动唤取",
    "角色忆旅唤取",
];

/// 由卡池编号查名称。
pub fn pool_name(code: u32) -> Option<&'static str> {
    POOLS.iter().find(|(c, _)| *c == code).map(|(_, n)| *n)
}

/// 由卡池名称查编号。
pub fn pool_code(name: &str) -> Option<u32> {
    POOLS.iter().find(|(_, n)| *n == name).map(|(c, _)| *c)
}

/// 把编号、标准池名或别名统一成标准池名。
pub fn normalize_pool_name(input: &str) -> Option<&'static str> {
    let text = input.trim();
    if let Ok(code) = text.parse::<u32>() {
        return pool_name(code);
    }
    if let Some(name) = POOLS.iter().find(|(_, n)| *n == text).map(|(_, n)| *n) {
        return Some(name);
    }
    let alias = match text {
        "角色精准调谐-2" | "武器活动唤取" => "武器精准调谐",
        "全频调谐" | "武器常驻唤取" => "武器调谐（常驻池）",
        "角色活动唤取" => "角色精准调谐",
        "角色常驻唤取" => "角色调谐（常驻池）",
        _ => return None,
    };
    Some(alias)
}

pub fn is_limited(name: &str) -> bool {
    LIMITED_POOLS.contains(&name)
}

pub fn is_character_limited(name: &str) -> bool {
    CHARACTER_LIMITED_POOLS.contains(&name)
}

/// 是否为常驻五星（非 UP）。
pub fn is_permanent(name: &str, resource_id: u64) -> bool {
    PERMANENT_NAMES.contains(&name) || PERMANENT_IDS.contains(&resource_id)
}

/// 接口 cardPoolType 可能为字符串或整数，统一成字符串。
fn is_false(value: &bool) -> bool {
    !*value
}

fn deserialize_pool_type<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(text) => text,
        serde_json::Value::Number(number) => number.to_string(),
        other => other.to_string(),
    })
}

/// 单条抽卡记录，字段与接口返回保持一致。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GachaRecord {
    #[serde(
        rename = "cardPoolType",
        default,
        deserialize_with = "deserialize_pool_type"
    )]
    pub card_pool_type: String,
    #[serde(rename = "resourceId", default)]
    pub resource_id: u64,
    #[serde(rename = "qualityLevel", default)]
    pub quality_level: u32,
    #[serde(rename = "resourceType", default)]
    pub resource_type: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub time: String,
    /// 该条记录之前的历史存在缺口，统计时从此条重新计数。
    #[serde(rename = "historyGapBefore", default, skip_serializing_if = "is_false")]
    pub history_gap_before: bool,
}

impl GachaRecord {
    pub fn is_five_star(&self) -> bool {
        self.quality_level == 5
    }

    pub fn is_up(&self) -> bool {
        !is_permanent(&self.name, self.resource_id)
    }

    /// 用于跨页与跨来源去重的键，忽略 resourceType 差异。
    pub fn match_key(&self) -> (String, u64, u32, String, u32, String) {
        (
            self.card_pool_type.clone(),
            self.resource_id,
            self.quality_level,
            self.name.clone(),
            self.count,
            self.time.clone(),
        )
    }
}
