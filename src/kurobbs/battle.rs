//! 库街区战绩、角色基础数据接口的响应模型与解析。

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::api::KuroError;

fn parse_value<T: serde::de::DeserializeOwned>(data: &Value) -> Result<T, KuroError> {
    serde_json::from_value(data.clone()).map_err(|_| KuroError::Json)
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoxEntry {
    #[serde(default)]
    pub box_name: String,
    #[serde(default)]
    pub num: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedCount {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub num: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub id: i64,
    #[serde(default)]
    pub creat_time: Option<i64>,
    #[serde(default)]
    pub active_days: Option<i64>,
    #[serde(default)]
    pub level: Option<i64>,
    #[serde(default)]
    pub world_level: Option<i64>,
    #[serde(default)]
    pub role_num: Option<i64>,
    #[serde(default)]
    pub big_count: Option<i64>,
    #[serde(default)]
    pub small_count: Option<i64>,
    #[serde(default)]
    pub achievement_count: Option<i64>,
    #[serde(default)]
    pub achievement_star: Option<i64>,
    #[serde(default)]
    pub box_list: Option<Vec<Option<BoxEntry>>>,
    #[serde(default)]
    pub treasure_box_list: Option<Vec<Option<NamedCount>>>,
    #[serde(default)]
    pub phantom_box_list: Option<Vec<Option<NamedCount>>>,
    #[serde(default)]
    pub weekly_inst_count: Option<i64>,
    #[serde(default)]
    pub weekly_inst_count_limit: Option<i64>,
    #[serde(default)]
    pub store_energy: Option<i64>,
    #[serde(default)]
    pub store_energy_limit: Option<i64>,
    #[serde(default)]
    pub rouge_score: Option<i64>,
    #[serde(default)]
    pub rouge_score_limit: Option<i64>,
    #[serde(default)]
    pub show_to_guest: Option<bool>,
}

impl BaseData {
    pub fn is_full(&self) -> bool {
        self.creat_time.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleSkin {
    #[serde(default)]
    pub is_addition: Option<bool>,
    #[serde(default)]
    pub pic_url: Option<String>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub quality: Option<i64>,
    #[serde(default)]
    pub quality_name: Option<String>,
    #[serde(default)]
    pub skin_icon: Option<String>,
    #[serde(default)]
    pub skin_id: Option<i64>,
    #[serde(default)]
    pub skin_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleSummary {
    #[serde(default)]
    pub role_id: i64,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub breach: Option<i64>,
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub role_icon_url: Option<String>,
    #[serde(default)]
    pub role_pic_url: Option<String>,
    #[serde(default)]
    pub star_level: i64,
    #[serde(default)]
    pub attribute_id: i64,
    #[serde(default)]
    pub attribute_name: Option<String>,
    #[serde(default)]
    pub weapon_type_id: i64,
    #[serde(default)]
    pub weapon_type_name: Option<String>,
    #[serde(default)]
    pub acronym: Option<String>,
    #[serde(default)]
    pub chain_unlock_num: Option<i64>,
    #[serde(default)]
    pub is_main_role: Option<bool>,
    #[serde(default)]
    pub total_skill_level: Option<i64>,
    #[serde(default)]
    pub role_skin: Option<RoleSkin>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleData {
    #[serde(default)]
    pub role_list: Vec<RoleSummary>,
    #[serde(default)]
    pub show_role_id_list: Option<Vec<i64>>,
    #[serde(default)]
    pub show_to_guest: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chain {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub unlocked: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Weapon {
    #[serde(default)]
    pub weapon_id: i64,
    #[serde(default)]
    pub weapon_name: String,
    #[serde(default)]
    pub weapon_type: i64,
    #[serde(default)]
    pub weapon_star_level: i64,
    #[serde(default)]
    pub weapon_icon: Option<String>,
    #[serde(default)]
    pub weapon_effect_name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponData {
    #[serde(default)]
    pub weapon: Weapon,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub breach: Option<i64>,
    #[serde(default)]
    pub reson_level: Option<i64>,
    #[serde(default)]
    pub main_prop_list: Option<Vec<Props>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhantomProp {
    #[serde(default)]
    pub phantom_prop_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub phantom_id: i64,
    #[serde(default)]
    pub quality: i64,
    #[serde(default)]
    pub cost: i64,
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub skill_description: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetterDetail {
    #[serde(default)]
    pub group_id: i64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub num: i64,
    #[serde(default)]
    pub first_description: Option<String>,
    #[serde(default)]
    pub second_description: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Props {
    #[serde(default)]
    pub attribute_name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub attribute_value: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquipPhantom {
    #[serde(default)]
    pub phantom_prop: Option<PhantomProp>,
    #[serde(default)]
    pub cost: i64,
    #[serde(default)]
    pub quality: i64,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub fetter_detail: Option<FetterDetail>,
    #[serde(default)]
    pub main_props: Option<Vec<Props>>,
    #[serde(default)]
    pub sub_props: Option<Vec<Props>>,
}

impl EquipPhantom {
    pub fn all_props(&self) -> Vec<Props> {
        let mut props = self.main_props.clone().unwrap_or_default();
        props.extend(self.sub_props.clone().unwrap_or_default());
        props
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EquipPhantomData {
    #[serde(default)]
    pub cost: i64,
    #[serde(default)]
    pub equip_phantom_list: Option<Vec<Option<EquipPhantom>>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Skill {
    #[serde(default)]
    pub id: i64,
    #[serde(default, rename = "type")]
    pub skill_type: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub icon_url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillData {
    #[serde(default)]
    pub skill: Skill,
    #[serde(default)]
    pub level: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillBranch {
    #[serde(default)]
    pub active_pic: String,
    #[serde(default)]
    pub branch_id: i64,
    #[serde(default)]
    pub branch_name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub pic: String,
    #[serde(default)]
    pub skill_icon: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleDetail {
    #[serde(default)]
    pub role: RoleSummary,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub chain_list: Vec<Chain>,
    #[serde(default)]
    pub weapon_data: WeaponData,
    #[serde(default)]
    pub phantom_data: Option<EquipPhantomData>,
    #[serde(default)]
    pub equip_phantom_add_prop_list: Option<Vec<Props>>,
    #[serde(default)]
    pub equip_phantom_attribute_list: Option<Vec<Props>>,
    #[serde(default)]
    pub skill_list: Vec<SkillData>,
    #[serde(default)]
    pub active_branch_id: i64,
    #[serde(default)]
    pub skill_branch_list: Option<Vec<SkillBranch>>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub role_attribute_list: Vec<Props>,
}

impl RoleDetail {
    pub fn chain_count(&self) -> u8 {
        self.chain_list
            .iter()
            .filter(|chain| chain.unlocked)
            .count()
            .min(6) as u8
    }

    pub fn chain_name(&self) -> String {
        const NAMES: [&str; 7] = ["零", "一", "二", "三", "四", "五", "六"];
        format!("{}链", NAMES[self.chain_count() as usize])
    }

    pub fn skill_level(&self, skill_type: &str) -> i64 {
        self.skill_list
            .iter()
            .filter(|skill| skill.skill.skill_type == skill_type)
            .map(|skill| skill.level.saturating_sub(1).max(0))
            .max()
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerRole {
    #[serde(default)]
    pub role_id: i64,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub skill_branch_index: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerFloor {
    #[serde(default)]
    pub floor: i64,
    #[serde(default)]
    pub pic_url: String,
    #[serde(default)]
    pub star: i64,
    #[serde(default)]
    pub role_list: Option<Vec<TowerRole>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerArea {
    #[serde(default)]
    pub area_id: i64,
    #[serde(default)]
    pub area_name: String,
    #[serde(default)]
    pub star: i64,
    #[serde(default)]
    pub max_star: i64,
    #[serde(default)]
    pub floor_list: Option<Vec<TowerFloor>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerDifficulty {
    #[serde(default)]
    pub difficulty: i64,
    #[serde(default)]
    pub difficulty_name: String,
    #[serde(default)]
    pub tower_area_list: Vec<TowerArea>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerReport {
    #[serde(default)]
    pub is_unlock: bool,
    #[serde(default)]
    pub season_end_time: Option<i64>,
    #[serde(default)]
    pub difficulty_list: Option<Vec<TowerDifficulty>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashRole {
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub role_id: i64,
    #[serde(default)]
    pub skill_branch_index: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashHalf {
    #[serde(default)]
    pub buff_description: String,
    #[serde(default)]
    pub buff_icon: String,
    #[serde(default)]
    pub buff_name: String,
    #[serde(default)]
    pub buff_quality: i64,
    #[serde(default)]
    pub role_list: Vec<SlashRole>,
    #[serde(default)]
    pub score: i64,
}

fn deserialize_non_null_vec<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    let items = Vec::<Option<T>>::deserialize(deserializer)?;
    Ok(items.into_iter().flatten().collect())
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashChallenge {
    #[serde(default)]
    pub challenge_id: i64,
    #[serde(default)]
    pub challenge_name: String,
    #[serde(
        default,
        deserialize_with = "deserialize_non_null_vec",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub half_list: Vec<SlashHalf>,
    #[serde(default)]
    pub rank: String,
    #[serde(default)]
    pub score: i64,
}

impl SlashChallenge {
    pub fn rank_grade(&self) -> String {
        self.rank.to_lowercase()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashDifficulty {
    #[serde(default)]
    pub all_score: i64,
    #[serde(default)]
    pub challenge_list: Vec<SlashChallenge>,
    #[serde(default)]
    pub difficulty: i64,
    #[serde(default)]
    pub difficulty_name: String,
    #[serde(default)]
    pub home_page_bg: String,
    #[serde(default)]
    pub max_score: i64,
    #[serde(default)]
    pub team_icon: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashReport {
    #[serde(default)]
    pub is_unlock: bool,
    #[serde(default)]
    pub season_end_time: i64,
    #[serde(default)]
    pub difficulty_list: Vec<SlashDifficulty>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixBuff {
    #[serde(default)]
    pub buff_icon: String,
    #[serde(default)]
    pub buff_id: i64,
    #[serde(default)]
    pub buff_name: String,
    #[serde(default)]
    pub desc: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixRole {
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub role_id: i64,
    #[serde(default)]
    pub skill_branch_index: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixTeam {
    #[serde(default)]
    pub boss_count: i64,
    #[serde(default)]
    pub buffs: Vec<MatrixBuff>,
    #[serde(default)]
    pub pass_boss: i64,
    #[serde(default)]
    pub role_icons: Vec<String>,
    #[serde(default)]
    pub role_list: Vec<MatrixRole>,
    #[serde(default)]
    pub round: i64,
    #[serde(default)]
    pub score: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixMode {
    #[serde(default)]
    pub has_record: bool,
    #[serde(default)]
    pub is_unlock: bool,
    #[serde(default)]
    pub mode_id: i64,
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub score: i64,
    #[serde(default)]
    pub boss_count: Option<i64>,
    #[serde(default)]
    pub pass_boss: Option<i64>,
    #[serde(default)]
    pub round: Option<i64>,
    #[serde(default)]
    pub teams: Vec<MatrixTeam>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixReport {
    #[serde(default)]
    pub is_unlock: bool,
    #[serde(default)]
    pub end_time: i64,
    #[serde(default)]
    pub mode_details: Vec<MatrixMode>,
    #[serde(default)]
    pub reward: i64,
    #[serde(default)]
    pub total_reward: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChallengeRole {
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub role_head_icon: String,
    #[serde(default)]
    pub role_level: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Challenge {
    #[serde(default)]
    pub challenge_id: i64,
    #[serde(default)]
    pub boss_head_icon: String,
    #[serde(default)]
    pub boss_icon_url: String,
    #[serde(default)]
    pub boss_level: i64,
    #[serde(default)]
    pub boss_name: String,
    #[serde(default)]
    pub pass_time: i64,
    #[serde(default)]
    pub difficulty: i64,
    #[serde(default)]
    pub roles: Option<Vec<ChallengeRole>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChallengeReport {
    #[serde(default)]
    pub is_unlock: bool,
    #[serde(default)]
    pub open: bool,
    #[serde(default)]
    pub challenge_info: BTreeMap<String, Vec<Challenge>>,
}

pub fn parse_base_data(data: &Value) -> Result<BaseData, KuroError> {
    parse_value(data)
}

pub fn parse_role_data(data: &Value) -> Result<RoleData, KuroError> {
    parse_value(data)
}

pub fn parse_role_detail(data: &Value) -> Result<RoleDetail, KuroError> {
    parse_value(data)
}

pub fn parse_tower_index(data: &Value) -> Result<TowerReport, KuroError> {
    parse_value(data)
}

pub fn parse_tower_detail(data: &Value) -> Result<TowerReport, KuroError> {
    parse_value(data)
}

pub fn parse_slash_index(data: &Value) -> Result<SlashReport, KuroError> {
    parse_value(data)
}

pub fn parse_slash_detail(data: &Value) -> Result<SlashReport, KuroError> {
    parse_value(data)
}

pub fn parse_matrix_index(data: &Value) -> Result<MatrixReport, KuroError> {
    parse_value(data)
}

pub fn parse_matrix_detail(data: &Value) -> Result<MatrixReport, KuroError> {
    parse_value(data)
}

pub fn parse_challenge_details(data: &Value) -> Result<ChallengeReport, KuroError> {
    parse_value(data)
}
