use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const RESUMABLE_ACTIONS: [&str; 3] = ["incremental-download", "checkout", "sync"];
const CHECKPOINT_SCHEMA: u32 = 1;
const PLAN_MAX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TransferProgress {
    pub action: String,
    pub label: String,
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: f64,
    pub percent: f64,
    pub eta_seconds: Option<f64>,
    pub file: Option<String>,
    pub downloading: bool,
    pub indeterminate: bool,
    pub updated_at_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DownloadCheckpoint {
    pub schema: u32,
    pub action: String,
    pub label: String,
    pub target: Option<String>,
    pub cache_mode: Option<String>,
    pub force_verify: bool,
    pub paused: bool,
    pub progress: TransferProgress,
    pub saved_at_ms: u64,
}

impl DownloadCheckpoint {
    fn is_valid(&self) -> bool {
        if self.schema != CHECKPOINT_SCHEMA {
            return false;
        }
        if !RESUMABLE_ACTIONS.contains(&self.action.as_str()) {
            return false;
        }
        if self.action == "checkout" {
            let valid_target = self
                .target
                .as_deref()
                .is_some_and(|target| ["cn", "bilibili", "global"].contains(&target));
            if !valid_target {
                return false;
            }
            if let Some(mode) = self.cache_mode.as_deref()
                && !["auto", "full", "patch"].contains(&mode)
            {
                return false;
            }
        }
        self.progress.completed_bytes
            <= self.progress.total_bytes.max(self.progress.completed_bytes)
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

pub fn checkpoint_path_for(settings_path: &Path) -> PathBuf {
    settings_path.with_file_name("download-checkpoint.json")
}

pub fn checkpoint_path() -> PathBuf {
    checkpoint_path_for(&crate::model::settings_path())
}

pub fn load_pending_at(path: &Path) -> Option<DownloadCheckpoint> {
    let bytes = fs::read(path).ok()?;
    let checkpoint: DownloadCheckpoint = serde_json::from_slice(&bytes).ok()?;
    checkpoint.is_valid().then_some(checkpoint)
}

pub fn load_pending() -> Option<DownloadCheckpoint> {
    load_pending_at(&checkpoint_path())
}

pub fn save_pending_at(checkpoint: &DownloadCheckpoint, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("无法创建下载断点目录：{error}"))?;
    }
    let json =
        serde_json::to_vec(checkpoint).map_err(|error| format!("无法编码下载断点：{error}"))?;
    let temp = path.with_file_name(format!(
        "download-checkpoint.json.{}.{}.tmp",
        std::process::id(),
        now_ms()
    ));
    fs::write(&temp, &json).map_err(|error| format!("无法写入下载断点：{error}"))?;
    if fs::rename(&temp, path).is_err() {
        let _ = fs::remove_file(path);
        if let Err(error) = fs::rename(&temp, path) {
            let _ = fs::remove_file(&temp);
            return Err(format!("无法保存下载断点：{error}"));
        }
    }
    Ok(())
}

pub fn save_pending(checkpoint: &DownloadCheckpoint) -> Result<(), String> {
    save_pending_at(checkpoint, &checkpoint_path())
}

pub fn discard_pending_at(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("无法丢弃已保存的下载进度：{error}")),
    }
}

pub fn discard_pending() -> Result<(), String> {
    discard_pending_at(&checkpoint_path())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdatePlan {
    pub available: bool,
    pub ready: bool,
    pub predownload: bool,
    pub release_kind: String,
    pub apply_policy: String,
    pub server: String,
    pub tier: String,
    pub target_version: String,
    pub from_version: String,
    pub to_version: String,
}

fn plan_path(game_dir: &Path) -> PathBuf {
    game_dir
        .join(".ww_manager")
        .join("download")
        .join("packs")
        .join("plan.json")
}

pub fn read_update_plan(game_dir: &Path) -> UpdatePlan {
    let path = plan_path(game_dir);
    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => return UpdatePlan::default(),
    };
    if !metadata.is_file() || metadata.len() > PLAN_MAX_BYTES {
        return UpdatePlan::default();
    }
    let Ok(bytes) = fs::read(&path) else {
        return UpdatePlan::default();
    };
    let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
        return UpdatePlan::default();
    };
    let Some(object) = value.as_object() else {
        return UpdatePlan::default();
    };
    if object.get("schema").and_then(Value::as_u64) != Some(1) {
        return UpdatePlan::default();
    }
    let Some(packs) = object.get("packs").and_then(Value::as_object) else {
        return UpdatePlan::default();
    };
    let Some(common) = packs.get("common").and_then(Value::as_object) else {
        return UpdatePlan::default();
    };
    let text = |value: Option<&Value>| -> String {
        value
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let from_version = text(common.get("from_version"));
    let to_version = text(common.get("to_version"));
    if from_version.is_empty() || to_version.is_empty() {
        return UpdatePlan::default();
    }
    UpdatePlan {
        available: true,
        ready: object
            .get("ready")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        predownload: object
            .get("predownload")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        release_kind: text(object.get("release_kind")),
        apply_policy: text(object.get("apply_policy")),
        server: text(object.get("server")),
        tier: text(object.get("tier")),
        target_version: to_version.clone(),
        from_version,
        to_version,
    }
}
