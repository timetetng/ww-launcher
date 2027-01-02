//! 战绩快照的派生数据：角色链数索引、限定五星金数与深境区筛选。

use std::collections::BTreeMap;

use super::battle::{RoleData, TowerDifficulty, TowerReport};

pub const ABYSS_DIFFICULTY: i64 = 3;
pub const ABYSS_DIFFICULTY_NAME: &str = "深境区";

const STANDARD_FIVE_STARS: [i64; 5] = [1104, 1203, 1301, 1405, 1503];
const NON_LIMITED_FIVE_STARS: [i64; 8] = [1501, 1502, 1604, 1605, 1406, 1408, 1309, 1310];

pub fn is_abyss_difficulty(difficulty: &TowerDifficulty) -> bool {
    difficulty.difficulty == ABYSS_DIFFICULTY
        || difficulty.difficulty_name.trim() == ABYSS_DIFFICULTY_NAME
}

pub fn select_abyss_difficulty(report: &TowerReport) -> Option<&TowerDifficulty> {
    report
        .difficulty_list
        .as_ref()
        .and_then(|list| list.iter().find(|item| is_abyss_difficulty(item)))
}

pub fn filter_abyss_report(report: &TowerReport) -> TowerReport {
    let difficulty_list = report
        .difficulty_list
        .as_ref()
        .map(|list| {
            list.iter()
                .filter(|item| is_abyss_difficulty(item))
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    TowerReport {
        is_unlock: report.is_unlock,
        season_end_time: report.season_end_time,
        difficulty_list: Some(difficulty_list),
    }
}

pub fn is_limited_5star(role_id: i64, star_level: i64) -> bool {
    star_level == 5
        && !STANDARD_FIVE_STARS.contains(&role_id)
        && !NON_LIMITED_FIVE_STARS.contains(&role_id)
}

/// 限定五星角色的金数：链数 + 1；非限定五星或四星返回 None。
pub fn limited_gold_count(role_id: i64, star_level: i64, chain_count: u8) -> Option<u8> {
    if !is_limited_5star(role_id, star_level) {
        return None;
    }
    Some(chain_count.min(6) + 1)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleMeta {
    pub role_id: i64,
    pub role_name: String,
    pub star_level: i64,
    pub chain_count: u8,
    pub icon_url: Option<String>,
}

impl RoleMeta {
    pub fn is_limited_5star(&self) -> bool {
        is_limited_5star(self.role_id, self.star_level)
    }

    pub fn limited_gold(&self) -> Option<u8> {
        limited_gold_count(self.role_id, self.star_level, self.chain_count)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleIndex {
    roles: BTreeMap<i64, RoleMeta>,
}

impl RoleIndex {
    pub fn from_role_data(data: &RoleData) -> Self {
        let mut roles = BTreeMap::new();
        for role in &data.role_list {
            let chain_count = role.chain_unlock_num.unwrap_or(0).clamp(0, 6) as u8;
            roles.insert(
                role.role_id,
                RoleMeta {
                    role_id: role.role_id,
                    role_name: role.role_name.clone(),
                    star_level: role.star_level,
                    chain_count,
                    icon_url: role
                        .role_icon_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|url| !url.is_empty())
                        .map(str::to_string),
                },
            );
        }
        Self { roles }
    }

    pub fn get(&self, role_id: i64) -> Option<&RoleMeta> {
        self.roles.get(&role_id)
    }

    pub fn chain_count(&self, role_id: i64) -> Option<u8> {
        self.roles.get(&role_id).map(|role| role.chain_count)
    }

    pub fn limited_gold(&self, role_id: i64) -> Option<u8> {
        self.roles.get(&role_id).and_then(RoleMeta::limited_gold)
    }

    pub fn team_limited_gold(&self, role_ids: &[i64]) -> u32 {
        let mut seen = BTreeMap::new();
        let mut total = 0u32;
        for role_id in role_ids {
            if seen.insert(*role_id, ()).is_some() {
                continue;
            }
            total += self.limited_gold(*role_id).unwrap_or(0) as u32;
        }
        total
    }

    pub fn len(&self) -> usize {
        self.roles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.roles.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kurobbs::battle::{parse_role_data, parse_tower_detail, parse_tower_index};

    fn tower_with(difficulties: Vec<(i64, &str)>) -> TowerReport {
        TowerReport {
            is_unlock: true,
            season_end_time: Some(123),
            difficulty_list: Some(
                difficulties
                    .into_iter()
                    .map(|(difficulty, difficulty_name)| TowerDifficulty {
                        difficulty,
                        difficulty_name: difficulty_name.into(),
                        tower_area_list: Vec::new(),
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn abyss_filter_does_not_depend_on_array_order() {
        let report = tower_with(vec![
            (4, "超载区"),
            (1, "稳定区"),
            (3, "深境区"),
            (2, "实验区"),
        ]);
        let selected = select_abyss_difficulty(&report).unwrap();
        assert_eq!(selected.difficulty, 3);
        assert_eq!(selected.difficulty_name, "深境区");
        let filtered = filter_abyss_report(&report);
        let list = filtered.difficulty_list.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].difficulty, 3);
    }

    #[test]
    fn abyss_filter_matches_name_or_numeric_difficulty() {
        let by_id = tower_with(vec![(1, "稳定区"), (3, "未知区")]);
        assert!(select_abyss_difficulty(&by_id).is_some());
        let by_name = tower_with(vec![(9, "深境区")]);
        assert!(select_abyss_difficulty(&by_name).is_some());
        let none = tower_with(vec![(1, "稳定区"), (2, "实验区"), (4, "超载区")]);
        assert!(select_abyss_difficulty(&none).is_none());
    }

    #[test]
    fn abyss_filter_reads_real_fixtures() {
        let index: TowerReport = parse_tower_index(
            &serde_json::from_str(include_str!("fixtures/tower_index_real.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(select_abyss_difficulty(&index).unwrap().difficulty, 3);
        let detail: TowerReport = parse_tower_detail(
            &serde_json::from_str(include_str!("fixtures/tower_detail_real.json")).unwrap(),
        )
        .unwrap();
        assert!(select_abyss_difficulty(&detail).is_none());
    }

    #[test]
    fn limited_five_star_gold_is_chain_plus_one() {
        assert_eq!(limited_gold_count(1304, 5, 0), Some(1));
        assert_eq!(limited_gold_count(1304, 5, 2), Some(3));
        assert_eq!(limited_gold_count(1304, 5, 6), Some(7));
        assert_eq!(limited_gold_count(1304, 5, 99), Some(7));
        for excluded in [1104, 1203, 1301, 1405, 1503] {
            assert_eq!(limited_gold_count(excluded, 5, 6), None, "{excluded}");
        }
        for excluded in [1501, 1502, 1604, 1605, 1406, 1408, 1309, 1310] {
            assert_eq!(limited_gold_count(excluded, 5, 6), None, "{excluded}");
        }
        assert_eq!(limited_gold_count(1402, 4, 6), None);
        assert_eq!(limited_gold_count(1304, 4, 6), None);
    }

    #[test]
    fn role_index_reads_chain_count_and_team_gold() {
        let raw: serde_json::Value =
            serde_json::from_str(include_str!("fixtures/role_data_real.json")).unwrap();
        let data = parse_role_data(&raw).unwrap();
        let index = RoleIndex::from_role_data(&data);
        assert_eq!(index.len(), 3);
        assert_eq!(index.chain_count(1402), Some(6));
        assert_eq!(index.limited_gold(1402), None);

        let custom: serde_json::Value = serde_json::json!({
            "roleList": [
                {"roleId": 1304, "roleName": "今汐", "starLevel": 5, "chainUnlockNum": 2},
                {"roleId": 1205, "roleName": "相里要", "starLevel": 5, "chainUnlockNum": 0},
                {"roleId": 1501, "roleName": "漂泊者", "starLevel": 5, "chainUnlockNum": 6},
                {"roleId": 1402, "roleName": "秧秧", "starLevel": 4, "chainUnlockNum": 6}
            ]
        });
        let index = RoleIndex::from_role_data(&parse_role_data(&custom).unwrap());
        assert_eq!(index.chain_count(1304), Some(2));
        assert_eq!(index.limited_gold(1304), Some(3));
        assert_eq!(index.limited_gold(1205), Some(1));
        assert_eq!(index.limited_gold(1501), None);
        assert_eq!(index.limited_gold(1402), None);
        assert_eq!(index.team_limited_gold(&[1304, 1205, 1501, 1402]), 4);
        assert_eq!(index.team_limited_gold(&[1304, 1304]), 3);
    }
}
