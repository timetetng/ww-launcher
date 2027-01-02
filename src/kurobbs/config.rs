//! 库街区凭据配置与每日数据快照的本地读写。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::model::{DailyData, GameRole};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct KurobbsConfig {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub b_at: String,
    #[serde(default)]
    pub role_id: String,
    #[serde(default)]
    pub server_id: String,
    #[serde(default)]
    pub role_name: String,
    #[serde(default)]
    pub updated_at: i64,
}

impl std::fmt::Debug for KurobbsConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KurobbsConfig")
            .field(
                "token",
                &if self.token.is_empty() {
                    ""
                } else {
                    "<redacted>"
                },
            )
            .field(
                "b_at",
                &if self.b_at.is_empty() {
                    ""
                } else {
                    "<redacted>"
                },
            )
            .field("role_id", &self.role_id)
            .field("server_id", &self.server_id)
            .field("role_name", &self.role_name)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

impl KurobbsConfig {
    pub fn has_token(&self) -> bool {
        !self.token.trim().is_empty()
    }

    pub fn clear_session(&mut self) {
        self.b_at.clear();
        self.role_id.clear();
        self.server_id.clear();
        self.role_name.clear();
    }

    /// 当前选中的游戏账号；所有带 roleId/serverId 的查询都以它为准。
    pub fn selected_account(&self) -> Option<SelectedAccount<'_>> {
        let role_id = self.role_id.trim();
        let server_id = self.server_id.trim();
        if role_id.is_empty() || server_id.is_empty() {
            return None;
        }
        Some(SelectedAccount {
            role_id,
            server_id,
            role_name: self.role_name.trim(),
        })
    }

    pub fn select_role(&mut self, role: &GameRole) {
        self.role_id = role.role_id.clone();
        self.server_id = role.server_id.clone();
        self.role_name = role.role_name.clone();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedAccount<'a> {
    pub role_id: &'a str,
    pub server_id: &'a str,
    pub role_name: &'a str,
}

/// 与 settings.json 放在同一目录，便于 --config 隔离测试环境。
pub fn config_path(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("kurobbs.json")
}

pub const SNAPSHOT_SCHEMA_VERSION: u32 = 1;

pub fn snapshot_path(role_id: &str) -> PathBuf {
    snapshot_path_in(&data_home(), role_id)
}

pub fn snapshot_dir(role_id: &str) -> PathBuf {
    snapshot_dir_in(&data_home(), role_id)
}

pub(crate) fn snapshot_dir_in(data_root: &Path, role_id: &str) -> PathBuf {
    data_root.join("ww-launcher").join("kurobbs").join(role_id)
}

pub(crate) fn snapshot_path_in(data_root: &Path, role_id: &str) -> PathBuf {
    snapshot_dir_in(data_root, role_id).join("daily.json")
}

pub fn snapshot_file(role_id: &str, name: &str) -> PathBuf {
    snapshot_dir(role_id).join(format!("{name}.json"))
}

fn default_schema_version() -> u32 {
    SNAPSHOT_SCHEMA_VERSION
}

pub fn sign_in_path(role_id: &str) -> PathBuf {
    sign_in_path_in(&data_home(), role_id)
}

pub const AUTO_SYNC_INTERVAL_SECS: i64 = 3600;
pub const AUTO_SYNC_THROTTLE_SECS: u64 = 60;

pub fn sync_state_path(role_id: &str) -> PathBuf {
    sync_state_path_in(&data_home(), role_id)
}

pub(crate) fn sync_state_path_in(data_root: &Path, role_id: &str) -> PathBuf {
    data_root
        .join("ww-launcher")
        .join("kurobbs")
        .join(role_id)
        .join("sync_state.json")
}

pub(crate) fn sign_in_path_in(data_root: &Path, role_id: &str) -> PathBuf {
    data_root
        .join("ww-launcher")
        .join("kurobbs")
        .join(role_id)
        .join("sign_in.json")
}

fn data_home() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".local")
                .join("share")
        })
}

pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

pub fn local_offset(epoch: i64) -> Option<OffsetDateTime> {
    let utc = OffsetDateTime::from_unix_timestamp(epoch).ok()?;
    let offset = time::UtcOffset::local_offset_at(utc).unwrap_or(time::UtcOffset::UTC);
    Some(utc.to_offset(offset))
}

pub fn local_date_string(epoch: i64) -> String {
    let Some(local) = local_offset(epoch) else {
        return "1970-01-01".into();
    };
    format!(
        "{:04}-{:02}-{:02}",
        local.year(),
        u8::from(local.month()),
        local.day()
    )
}

pub fn local_month_string(epoch: i64) -> String {
    let Some(local) = local_offset(epoch) else {
        return "01".into();
    };
    format!("{:02}", u8::from(local.month()))
}

pub fn load_config(path: &Path) -> Result<Option<KurobbsConfig>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法读取库街区配置 {}：{error}", path.display())),
    };
    let config: KurobbsConfig = serde_json::from_str(&text)
        .map_err(|_| format!("库街区配置格式错误：{}", path.display()))?;
    Ok(Some(config))
}

/// 以 0600 权限写入配置；写入后再次设置权限以覆盖旧文件的宽松权限。
pub fn save_config(path: &Path, config: &KurobbsConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建库街区配置目录 {}：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(config)
        .map_err(|error| format!("无法序列化库街区配置：{error}"))?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| format!("无法写入库街区配置 {}：{error}", path.display()))?;
    file.write_all(text.as_bytes())
        .map_err(|error| format!("无法写入库街区配置 {}：{error}", path.display()))?;
    file.flush()
        .map_err(|error| format!("无法写入库街区配置 {}：{error}", path.display()))?;
    let mut permissions = fs::metadata(path)
        .map_err(|error| format!("无法读取库街区配置权限 {}：{error}", path.display()))?
        .permissions();
    permissions.set_mode(0o600);
    fs::set_permissions(path, permissions)
        .map_err(|error| format!("无法设置库街区配置权限 {}：{error}", path.display()))?;
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    #[serde(default)]
    pub last_success_at: i64,
}

pub fn load_sync_state(path: &Path) -> Result<Option<SyncState>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法读取同步记录 {}：{error}", path.display())),
    };
    let state: SyncState =
        serde_json::from_str(&text).map_err(|_| format!("同步记录格式错误：{}", path.display()))?;
    Ok(Some(state))
}

pub fn save_sync_state(path: &Path, state: &SyncState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建同步记录目录 {}：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(state)
        .map_err(|error| format!("无法序列化同步记录：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)
        .map_err(|error| format!("无法写入同步记录 {}：{error}", tmp.display()))?;
    fs::rename(&tmp, path)
        .map_err(|error| format!("无法更新同步记录 {}：{error}", path.display()))?;
    Ok(())
}

pub fn sync_due(now: i64, last_success_at: Option<i64>) -> bool {
    match last_success_at {
        None => true,
        Some(last) if last <= 0 => true,
        Some(last) => now < last || now - last >= AUTO_SYNC_INTERVAL_SECS,
    }
}

pub fn auto_sync_allowed(
    now: i64,
    last_success_at: Option<i64>,
    in_flight: bool,
    since_last_attempt: Option<Duration>,
) -> bool {
    if in_flight || !sync_due(now, last_success_at) {
        return false;
    }
    match since_last_attempt {
        None => true,
        Some(elapsed) => elapsed >= Duration::from_secs(AUTO_SYNC_THROTTLE_SECS),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInRecord {
    #[serde(default)]
    pub last_sign_date: String,
    #[serde(default)]
    pub last_attempt_at: i64,
    #[serde(default)]
    pub last_error: Option<String>,
}

pub fn signed_on(record: &SignInRecord, date: &str) -> bool {
    record.last_sign_date == date
}

pub fn load_sign_in_record(path: &Path) -> Result<Option<SignInRecord>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法读取签到记录 {}：{error}", path.display())),
    };
    let record: SignInRecord =
        serde_json::from_str(&text).map_err(|_| format!("签到记录格式错误：{}", path.display()))?;
    Ok(Some(record))
}

pub fn save_sign_in_record(path: &Path, record: &SignInRecord) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建签到记录目录 {}：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(record)
        .map_err(|error| format!("无法序列化签到记录：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)
        .map_err(|error| format!("无法写入签到记录 {}：{error}", tmp.display()))?;
    fs::rename(&tmp, path)
        .map_err(|error| format!("无法更新签到记录 {}：{error}", path.display()))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailySnapshot {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub fetched_at: i64,
    pub role_id: String,
    pub server_id: String,
    pub data: DailyData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot<T> {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub fetched_at: i64,
    pub role_id: String,
    pub server_id: String,
    pub data: T,
}

pub fn save_snapshot<T: Serialize>(path: &Path, snapshot: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("无法创建库街区快照目录 {}：{error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(snapshot)
        .map_err(|error| format!("无法序列化库街区快照：{error}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)
        .map_err(|error| format!("无法写入库街区快照 {}：{error}", tmp.display()))?;
    fs::rename(&tmp, path)
        .map_err(|error| format!("无法更新库街区快照 {}：{error}", path.display()))?;
    Ok(())
}

pub fn load_snapshot(path: &Path) -> Result<Option<DailySnapshot>, String> {
    load_snapshot_as(path)
}

pub fn load_data_snapshot<T: for<'de> Deserialize<'de>>(
    path: &Path,
) -> Result<Option<Snapshot<T>>, String> {
    load_snapshot_as(path)
}

fn load_snapshot_as<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("无法读取库街区快照 {}：{error}", path.display())),
    };
    let snapshot: T = serde_json::from_str(&text)
        .map_err(|_| format!("库街区快照格式错误：{}", path.display()))?;
    Ok(Some(snapshot))
}
