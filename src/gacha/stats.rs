//! 抽卡统计聚合：出金率、平均出金抽数、UP 歪率、大保底与多池汇总。

use std::collections::BTreeMap;

use serde::Serialize;

use super::model::{GachaRecord, POOLS, is_character_limited, is_limited};

/// 单条五星摘要。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FiveStar {
    pub name: String,
    pub resource_id: u64,
    pub resource_type: String,
    pub time: String,
    /// 距离上一条五星（或历史断点）的抽数。
    pub pity: u32,
    /// 是否限定 UP 五星。
    pub is_up: bool,
    /// 是否处于大保底（上一条五星不是 UP）。
    pub guaranteed: bool,
}

/// 单个卡池统计，字段命名与 xwuid 统计口径保持一致。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PoolStat {
    pub pool: String,
    pub total: u32,
    pub rank_s_count: u32,
    pub up_count: u32,
    pub lose_count: u32,
    pub char_gold: u32,
    pub weapon_gold: u32,
    /// 平均每个五星的抽数。
    pub avg: f64,
    /// 平均每个 UP 五星的抽数（所有五星抽数之和 / UP 个数）。
    pub avg_up: f64,
    /// avg_up 非零时取 avg_up，否则取 avg。
    pub combined_avg: f64,
    /// 出金率（五星数 / 总抽数）。
    pub five_star_rate: f64,
    /// 限定池歪率（非 UP 五星数 / 五星数），非限定池为 None。
    pub loss_rate: Option<f64>,
    /// 距上一条五星的垫抽数。
    pub remain: u32,
    /// 每条五星对应的抽数序列（按时间从旧到新）。
    pub pities: Vec<u32>,
    /// 角色限定池大保底五星数量。
    pub guaranteed_up_count: u32,
    /// 下一次五星是否为大保底。
    pub next_is_guaranteed: bool,
    pub five_stars: Vec<FiveStar>,
    pub time_range: Option<(String, String)>,
}

/// 多池合并后的总览。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GachaSummary {
    pub pools: Vec<PoolStat>,
    pub total: u32,
    pub rank_s_count: u32,
    pub up_count: u32,
    pub lose_count: u32,
    pub char_gold: u32,
    pub weapon_gold: u32,
    pub avg: f64,
    pub avg_up: f64,
    pub combined_avg: f64,
    pub five_star_rate: f64,
    pub loss_rate: Option<f64>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// 计算单个卡池统计，记录输入顺序为从新到旧。
pub fn compute_pool_stat(pool: &str, records: &[GachaRecord]) -> PoolStat {
    let mut ordered: Vec<&GachaRecord> = records.iter().rev().collect();
    ordered.sort_by(|a, b| a.time.cmp(&b.time));

    let mut num: u32 = 1;
    let mut total: u32 = 0;
    let mut pities = Vec::new();
    let mut five_stars = Vec::new();
    let mut sum_pities: u64 = 0;

    for record in &ordered {
        if record.history_gap_before {
            num = 1;
        }
        if record.is_five_star() {
            let is_up = record.is_up();
            pities.push(num);
            sum_pities += u64::from(num);
            five_stars.push(FiveStar {
                name: record.name.clone(),
                resource_id: record.resource_id,
                resource_type: record.resource_type.clone(),
                time: record.time.clone(),
                pity: num,
                is_up,
                guaranteed: false,
            });
            num = 1;
        } else {
            num += 1;
        }
        total += 1;
    }

    let mut guaranteed_up_count = 0;
    let mut next_is_guaranteed = false;
    if is_character_limited(pool) {
        let mut previous_lose = false;
        for five in &mut five_stars {
            five.guaranteed = previous_lose;
            if previous_lose && five.is_up {
                guaranteed_up_count += 1;
            }
            previous_lose = !five.is_up;
        }
        next_is_guaranteed = previous_lose;
    }

    let rank_s_count = pities.len() as u32;
    let up_count = five_stars.iter().filter(|five| five.is_up).count() as u32;
    let lose_count = rank_s_count - up_count;
    let avg = if rank_s_count > 0 {
        round2(sum_pities as f64 / f64::from(rank_s_count))
    } else {
        0.0
    };
    let avg_up = if up_count > 0 {
        round2(sum_pities as f64 / f64::from(up_count))
    } else {
        0.0
    };
    let combined_avg = if avg_up > 0.0 {
        avg_up
    } else if avg > 0.0 {
        avg
    } else {
        0.0
    };
    let five_star_rate = if total > 0 {
        f64::from(rank_s_count) / f64::from(total)
    } else {
        0.0
    };
    let loss_rate = if is_limited(pool) && rank_s_count > 0 {
        Some(f64::from(lose_count) / f64::from(rank_s_count))
    } else {
        None
    };
    let time_range = ordered
        .first()
        .zip(ordered.last())
        .map(|(first, last)| (first.time.clone(), last.time.clone()));

    PoolStat {
        pool: pool.to_string(),
        total,
        rank_s_count,
        up_count,
        lose_count,
        char_gold: if pool == "角色精准调谐" {
            rank_s_count
        } else {
            0
        },
        weapon_gold: if pool == "武器精准调谐" {
            rank_s_count
        } else {
            0
        },
        avg,
        avg_up,
        combined_avg,
        five_star_rate,
        loss_rate,
        remain: num - 1,
        pities,
        guaranteed_up_count,
        next_is_guaranteed,
        five_stars,
        time_range,
    }
}

fn ordered_pool_names(pools: &BTreeMap<String, Vec<GachaRecord>>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (_, name) in POOLS {
        if pools.contains_key(name) {
            names.push(name.to_string());
        }
    }
    for key in pools.keys() {
        if !names.contains(key) {
            names.push(key.clone());
        }
    }
    names
}

/// 合并多个卡池的统计并计算总览。
pub fn summarize(pools: &BTreeMap<String, Vec<GachaRecord>>) -> GachaSummary {
    let pool_stats: Vec<PoolStat> = ordered_pool_names(pools)
        .iter()
        .map(|name| {
            let records = pools.get(name).map(Vec::as_slice).unwrap_or(&[]);
            compute_pool_stat(name, records)
        })
        .collect();

    let total: u32 = pool_stats.iter().map(|stat| stat.total).sum();
    let rank_s_count: u32 = pool_stats.iter().map(|stat| stat.rank_s_count).sum();
    let up_count: u32 = pool_stats.iter().map(|stat| stat.up_count).sum();
    let lose_count: u32 = pool_stats.iter().map(|stat| stat.lose_count).sum();
    let sum_pities: u64 = pool_stats
        .iter()
        .flat_map(|stat| stat.pities.iter())
        .map(|value| u64::from(*value))
        .sum();
    let avg = if rank_s_count > 0 {
        round2(sum_pities as f64 / f64::from(rank_s_count))
    } else {
        0.0
    };
    let avg_up = if up_count > 0 {
        round2(sum_pities as f64 / f64::from(up_count))
    } else {
        0.0
    };
    let combined_avg = if avg_up > 0.0 {
        avg_up
    } else if avg > 0.0 {
        avg
    } else {
        0.0
    };
    let five_star_rate = if total > 0 {
        f64::from(rank_s_count) / f64::from(total)
    } else {
        0.0
    };
    let limited_five: u32 = pool_stats
        .iter()
        .filter(|stat| is_limited(&stat.pool))
        .map(|stat| stat.rank_s_count)
        .sum();
    let limited_lose: u32 = pool_stats
        .iter()
        .filter(|stat| is_limited(&stat.pool))
        .map(|stat| stat.lose_count)
        .sum();
    let loss_rate = if limited_five > 0 {
        Some(f64::from(limited_lose) / f64::from(limited_five))
    } else {
        None
    };

    let char_gold = pool_stats.iter().map(|stat| stat.char_gold).sum();
    let weapon_gold = pool_stats.iter().map(|stat| stat.weapon_gold).sum();

    GachaSummary {
        pools: pool_stats,
        total,
        rank_s_count,
        up_count,
        lose_count,
        char_gold,
        weapon_gold,
        avg,
        avg_up,
        combined_avg,
        five_star_rate,
        loss_rate,
    }
}

/// 合并多份卡池记录表，每池内部按页合并去重。
pub fn merge_pool_maps(
    left: &BTreeMap<String, Vec<GachaRecord>>,
    right: &BTreeMap<String, Vec<GachaRecord>>,
) -> BTreeMap<String, Vec<GachaRecord>> {
    let mut merged = left.clone();
    for (pool, records) in right {
        let mut pages: Vec<Vec<GachaRecord>> = Vec::new();
        if let Some(existing) = merged.remove(pool) {
            pages.push(existing);
        }
        pages.push(records.clone());
        merged.insert(pool.clone(), super::api::merge_record_pages(&pages));
    }
    merged
}
