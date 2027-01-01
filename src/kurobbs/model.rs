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
pub struct NewTowerData {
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
pub struct ActivityReward {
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
pub struct ActivityData {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub close_txt: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub bg_img: Option<String>,
    #[serde(default)]
    pub ios_img: Option<String>,
    #[serde(default)]
    pub end_time: i64,
    #[serde(default)]
    pub core_rewards: Vec<ActivityReward>,
    #[serde(default)]
    pub big_card: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub small_card: Option<String>,
    #[serde(default)]
    pub border: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyData {
    #[serde(default)]
    pub game_id: i64,
    #[serde(default)]
    pub user_id: i64,
    #[serde(default)]
    pub server_time: i64,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub server_name: String,
    #[serde(default)]
    pub sign_in_url: Option<String>,
    #[serde(default)]
    pub sign_in_txt: String,
    #[serde(default)]
    pub has_sign_in: bool,
    #[serde(default)]
    pub role_id: String,
    #[serde(default)]
    pub role_name: String,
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
    pub new_tower_data: Option<NewTowerData>,
    #[serde(default)]
    pub weekly_frame_data: Option<WeeklyFrameData>,
    #[serde(default)]
    pub activity_data: Option<ActivityData>,
    #[serde(default)]
    pub download_url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameRole {
    #[serde(default)]
    pub game_id: i64,
    #[serde(default, deserialize_with = "string_or_number")]
    pub user_id: String,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub role_id: String,
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub role_num: i64,
    #[serde(default)]
    pub is_default: bool,
}

/// 接口的 userId 有时是字符串有时是数字，统一解析为字符串。
fn string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error;
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::String(text) => Ok(text),
        serde_json::Value::Number(number) => Ok(number.to_string()),
        serde_json::Value::Null => Ok(String::new()),
        other => Err(D::Error::custom(format!(
            "userId 需要字符串或数字，实际为 {other}"
        ))),
    }
}
