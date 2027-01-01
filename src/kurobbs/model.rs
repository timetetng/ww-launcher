//! 库街区接口数据模型。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnergyData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: String,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivenessData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: String,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattlePassData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TowerData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlashTowerData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyRougeData {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: Option<i64>,
    #[serde(default)]
    pub total: Option<i64>,
    #[serde(default)]
    pub refresh_time_stamp: Option<i64>,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyFrameData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreEnergyData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub img: Option<String>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<String>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub cur: i64,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub refresh_time_stamp: i64,
    #[serde(default)]
    pub time_pre_desc: Option<String>,
    #[serde(default)]
    pub expire_time_stamp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyData {
    #[serde(default)]
    pub game_id: i64,
    #[serde(default)]
    pub user_id: i64,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub role_id: String,
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub sign_in_txt: String,
    #[serde(default)]
    pub has_sign_in: bool,
    #[serde(default)]
    pub energy_data: EnergyData,
    #[serde(default)]
    pub liveness_data: LivenessData,
    #[serde(default)]
    pub battle_pass_data: Vec<BattlePassData>,
    #[serde(default)]
    pub store_energy_data: Option<StoreEnergyData>,
    #[serde(default)]
    pub tower_data: Option<TowerData>,
    #[serde(default)]
    pub slash_tower_data: Option<SlashTowerData>,
    #[serde(default)]
    pub weekly_data: Option<WeeklyData>,
    #[serde(default)]
    pub weekly_rouge_data: Option<WeeklyRougeData>,
    #[serde(default)]
    pub weekly_frame_data: Option<WeeklyFrameData>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRole {
    #[serde(default)]
    pub game_id: i64,
    #[serde(default)]
    pub user_id: i64,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub role_id: String,
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub role_num: i64,
}
