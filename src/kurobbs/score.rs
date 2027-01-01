//! 角色面板与声骸评分规则：纯函数实现，权重由调用方提供。

use std::collections::BTreeMap;

pub const PANEL_GRADE_THRESHOLDS: [(f64, &str); 5] = [
    (125.0, "sss"),
    (115.0, "ss"),
    (105.0, "s"),
    (90.0, "a"),
    (72.0, "b"),
];

pub const GRADE_LABELS: [&str; 6] = ["c", "b", "a", "s", "ss", "sss"];
pub const GRADE_RATIOS: [f64; 6] = [0.0, 0.48, 0.60, 0.70, 0.78, 0.84];

pub fn panel_grade(score: f64) -> &'static str {
    for (threshold, label) in PANEL_GRADE_THRESHOLDS {
        if score >= threshold {
            return label;
        }
    }
    "c"
}

pub fn ratio_grade(ratio: f64) -> &'static str {
    let mut grade = GRADE_LABELS[0];
    for (index, threshold) in GRADE_RATIOS.iter().enumerate() {
        if ratio >= *threshold {
            grade = GRADE_LABELS[index];
        }
    }
    grade
}

pub fn echo_grade(score: f64) -> &'static str {
    ratio_grade(score / 50.0)
}

pub fn total_echo_grade(score: f64) -> &'static str {
    ratio_grade(score / 250.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatProp {
    pub name: String,
    pub value: String,
}

impl StatProp {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EchoWeights {
    pub main_cost1: BTreeMap<String, f64>,
    pub main_cost3: BTreeMap<String, f64>,
    pub main_cost4: BTreeMap<String, f64>,
    pub sub: BTreeMap<String, f64>,
    pub skill: [f64; 4],
    pub max_raw: BTreeMap<u8, f64>,
}

impl EchoWeights {
    pub fn main_weights(&self, cost: u8) -> Option<&BTreeMap<String, f64>> {
        match cost {
            1 => Some(&self.main_cost1),
            3 => Some(&self.main_cost3),
            4 => Some(&self.main_cost4),
            _ => None,
        }
    }

    pub fn max_raw_for(&self, cost: u8) -> Option<f64> {
        self.max_raw
            .get(&cost)
            .copied()
            .filter(|value| *value > 0.0)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EntryScore {
    pub raw: f64,
    pub scaled: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EchoScore {
    pub raw: f64,
    pub score: f64,
    pub grade: &'static str,
    pub main: Vec<EntryScore>,
    pub sub: Vec<EntryScore>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn trunc2(value: f64) -> f64 {
    (value * 100.0).floor() / 100.0
}

pub fn parse_stat_value(value: &str) -> Option<f64> {
    let trimmed = value.trim();
    let numeric = trimmed.strip_suffix('%').unwrap_or(trimmed);
    numeric.trim().parse::<f64>().ok()
}

fn skill_category_index(name: &str) -> Option<usize> {
    match name {
        "普攻伤害加成" => Some(0),
        "重击伤害加成" => Some(1),
        "共鸣技能伤害加成" => Some(2),
        "共鸣解放伤害加成" => Some(3),
        _ => None,
    }
}

fn is_element_damage_bonus(name: &str) -> bool {
    name.ends_with("伤害加成")
        && name != "治疗效果加成"
        && !name.starts_with("技能")
        && skill_category_index(name).is_none()
}

pub fn stat_raw_score(
    cost: u8,
    prop: &StatProp,
    is_main: bool,
    weights: &EchoWeights,
    char_attribute: Option<&str>,
) -> f64 {
    let Some(value) = parse_stat_value(&prop.value) else {
        return 0.0;
    };
    let name = prop.name.as_str();
    if is_main {
        let Some(main) = weights.main_weights(cost) else {
            return 0.0;
        };
        if let Some(weight) = main.get(name) {
            return value * weight;
        }
        if cost == 3 && is_element_damage_bonus(name) {
            let generic = name == "属性伤害加成";
            let matches_attribute =
                char_attribute.is_some_and(|attribute| name == format!("{attribute}伤害加成"));
            if generic || matches_attribute {
                return value * main.get("属性伤害加成").copied().unwrap_or(0.0);
            }
        }
        return 0.0;
    }
    if let Some(weight) = weights.sub.get(name) {
        return value * weight;
    }
    if let Some(index) = skill_category_index(name) {
        let base = weights.sub.get("技能伤害加成").copied().unwrap_or(0.0);
        return value * base * weights.skill[index];
    }
    0.0
}

pub fn score_echo(
    cost: u8,
    main_props: &[StatProp],
    sub_props: &[StatProp],
    weights: &EchoWeights,
    char_attribute: Option<&str>,
) -> Option<EchoScore> {
    let max_raw = weights.max_raw_for(cost)?;
    let mut raw_total = 0.0;
    let mut main = Vec::with_capacity(main_props.len());
    for prop in main_props {
        let raw = stat_raw_score(cost, prop, true, weights, char_attribute);
        raw_total += raw;
        main.push(EntryScore {
            raw,
            scaled: trunc2(raw / max_raw * 50.0),
        });
    }
    let mut sub = Vec::with_capacity(sub_props.len());
    for prop in sub_props {
        let raw = stat_raw_score(cost, prop, false, weights, char_attribute);
        raw_total += raw;
        sub.push(EntryScore {
            raw,
            scaled: trunc2(raw / max_raw * 50.0),
        });
    }
    let score = trunc2(raw_total / max_raw * 50.0);
    Some(EchoScore {
        raw: raw_total,
        score,
        grade: echo_grade(score),
        main,
        sub,
    })
}

pub fn total_echo_score(echoes: &[EchoScore]) -> f64 {
    let total: f64 = echoes
        .iter()
        .map(|echo| if echo.score > 49.95 { 50.0 } else { echo.score })
        .sum();
    round2(total.min(250.0))
}

pub fn config_code(chain_count: u8, weapon_resonance_level: u8, signature_weapon: bool) -> String {
    let chain = chain_count.min(6);
    let rank = if signature_weapon {
        weapon_resonance_level.min(5)
    } else {
        0
    };
    format!("{chain}{rank}")
}

fn parse_weight_key(key: &str) -> (&str, Option<Vec<&str>>) {
    let Some(open) = key.find('[') else {
        return (key, None);
    };
    if !key.ends_with(']') {
        return (key, None);
    }
    let char_id = &key[..open];
    let conditions = key[open + 1..key.len() - 1]
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .collect::<Vec<_>>();
    (char_id, Some(conditions))
}

pub fn canonical_char_id(char_id: &str) -> &str {
    match char_id {
        "1502" => "1501",
        "1605" => "1604",
        "1408" => "1406",
        "1310" => "1309",
        other => other,
    }
}

pub fn select_weight<'a>(
    entries: &'a BTreeMap<String, String>,
    char_id: &str,
    code: Option<&str>,
) -> Option<&'a str> {
    let mut fallback = None;
    let wanted = canonical_char_id(char_id);
    for (key, value) in entries {
        let (key_char, conditions) = parse_weight_key(key);
        if canonical_char_id(key_char) != wanted {
            continue;
        }
        match conditions {
            None => fallback = Some(value.as_str()),
            Some(conditions) => {
                if code.is_some_and(|code| conditions.contains(&code)) {
                    return Some(value.as_str());
                }
            }
        }
    }
    fallback
}

pub fn energy_factor(energy_regen: f64, params: &PanelScoreParams) -> f64 {
    let recommended = params.energy_recommended;
    let low = params.energy_low_anchor.unwrap_or(recommended - 10.0);
    let high = params.energy_high_anchor.unwrap_or(recommended + 5.0);
    let floor_anchor = low - 10.0;
    if energy_regen <= floor_anchor {
        return params.energy_w_floor;
    }
    if energy_regen <= low {
        let t = (energy_regen - floor_anchor) / (low - floor_anchor);
        return params.energy_w_floor + t * (params.energy_w_mid - params.energy_w_floor);
    }
    if energy_regen <= recommended {
        let t = (energy_regen - low) / (recommended - low);
        return params.energy_w_mid + t * (1.0 - params.energy_w_mid);
    }
    if energy_regen <= high {
        let t = (energy_regen - recommended) / (high - recommended);
        return 1.0 + t * (params.energy_w_peak - 1.0);
    }
    params.energy_w_peak
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelStats {
    pub base_main: f64,
    pub main_percent: f64,
    pub main_flat: f64,
    pub crit_rate: f64,
    pub crit_dmg: f64,
    pub elemental_bonus: f64,
    pub damage_bonus: f64,
    pub skill_bonuses: [f64; 4],
    pub energy_regen: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelScoreParams {
    pub skill_weights: [f64; 4],
    pub energy_recommended: f64,
    pub energy_low_anchor: Option<f64>,
    pub energy_high_anchor: Option<f64>,
    pub energy_w_floor: f64,
    pub energy_w_mid: f64,
    pub energy_w_peak: f64,
}

impl Default for PanelScoreParams {
    fn default() -> Self {
        Self {
            skill_weights: [1.0; 4],
            energy_recommended: 120.0,
            energy_low_anchor: None,
            energy_high_anchor: None,
            energy_w_floor: 0.7,
            energy_w_mid: 0.8,
            energy_w_peak: 1.025,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PanelScore {
    pub raw: f64,
    pub max_raw: f64,
    pub score: f64,
    pub grade: &'static str,
}

fn panel_raw(stats: &PanelStats, params: &PanelScoreParams) -> f64 {
    let main = stats.base_main * (1.0 + stats.main_percent) + stats.main_flat;
    let crit = 1.0 + stats.crit_rate.clamp(0.0, 1.0) * stats.crit_dmg.max(0.0);
    let skill: f64 = stats
        .skill_bonuses
        .iter()
        .zip(params.skill_weights.iter())
        .map(|(bonus, weight)| bonus * weight)
        .sum();
    let damage = (1.0 + stats.elemental_bonus + stats.damage_bonus + skill).max(0.0);
    let energy = energy_factor(stats.energy_regen, params).max(0.0);
    main * crit * damage * energy
}

pub fn panel_score(
    current: &PanelStats,
    target: &PanelStats,
    params: &PanelScoreParams,
) -> PanelScore {
    let raw = panel_raw(current, params);
    let max_raw = panel_raw(target, params);
    if !raw.is_finite() || !max_raw.is_finite() || max_raw <= 0.0 {
        return PanelScore {
            raw,
            max_raw,
            score: 0.0,
            grade: "c",
        };
    }
    let score = (raw / max_raw * 150.0).clamp(0.0, 150.0);
    let score = round2(score);
    PanelScore {
        raw,
        max_raw,
        score,
        grade: panel_grade(score),
    }
}
