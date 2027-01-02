use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};

use super::output::CliIo;
use super::types::{CliError, Global};
use crate::model::{self, AppSettings, ConfigSnapshot, ResourceTier, game_path_from};
use crate::ops;
use crate::runtime;
use crate::transfer;
use crate::wallpaper;

pub(crate) fn backend_error(error: BackendError) -> CliError {
    CliError::runtime(model::friendly_error(&error))
}

pub(crate) fn spawn_backend() -> Result<BackendClient, CliError> {
    BackendClient::spawn(BackendConfig::default()).map_err(backend_error)
}

pub(crate) fn configured_game_dir(settings: &AppSettings, global: &Global) -> Option<PathBuf> {
    if let Some(raw) = &global.game_dir {
        return Some(runtime::expand_home(raw));
    }
    if !settings.game_dir.trim().is_empty() {
        return Some(PathBuf::from(settings.game_dir.trim()));
    }
    None
}

pub(crate) fn resolve_optional_game_dir(
    settings: &AppSettings,
    global: &Global,
    client: Option<&BackendClient>,
) -> Option<PathBuf> {
    if let Some(path) = configured_game_dir(settings, global) {
        return Some(path);
    }
    let client = client?;
    let value = client.config_list().ok()?;
    let config = ConfigSnapshot::from_value(&value).ok()?;
    game_path_from(settings, Some(&config))
}

pub(crate) fn resolve_game_dir(
    settings: &AppSettings,
    global: &Global,
    client: Option<&BackendClient>,
) -> Result<PathBuf, CliError> {
    resolve_optional_game_dir(settings, global, client).ok_or_else(|| {
        CliError::runtime("尚未设置游戏目录，请使用 --game-dir 指定或在配置中设置 game_dir")
    })
}

static CANCEL_PTR: AtomicPtr<AtomicBool> = AtomicPtr::new(std::ptr::null_mut());
static SIGNAL_INSTALLED: OnceLock<()> = OnceLock::new();

#[cfg(unix)]
extern "C" fn handle_sigint(_signal: i32) {
    let pointer = CANCEL_PTR.load(Ordering::Relaxed);
    if !pointer.is_null() {
        // The pointer targets the AtomicBool kept alive by CancelToken.
        unsafe {
            (*pointer).store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(unix)]
unsafe extern "C" {
    fn signal(signum: i32, handler: usize) -> usize;
}

pub(crate) fn install_cancel_handler() {
    SIGNAL_INSTALLED.get_or_init(|| {
        #[cfg(unix)]
        // SIGINT = 2; handler only stores to an atomic flag.
        unsafe {
            signal(2, handle_sigint as *const () as usize);
        }
    });
}

pub(crate) struct CancelToken {
    flag: Arc<AtomicBool>,
}

impl CancelToken {
    pub(crate) fn new() -> Self {
        install_cancel_handler();
        let flag = Arc::new(AtomicBool::new(false));
        CANCEL_PTR.store(Arc::as_ptr(&flag) as *mut AtomicBool, Ordering::SeqCst);
        Self { flag }
    }

    pub(crate) fn flag(&self) -> &Arc<AtomicBool> {
        &self.flag
    }
}

impl Drop for CancelToken {
    fn drop(&mut self) {
        CANCEL_PTR.store(std::ptr::null_mut(), Ordering::SeqCst);
    }
}

pub(crate) fn load_settings(global: &Global) -> AppSettings {
    AppSettings::load_from_with_pack_dir(&global.settings_path(), &global.wallpaper_dir())
}

pub(crate) fn save_settings(global: &Global, settings: &AppSettings) -> Result<(), CliError> {
    settings
        .save_to(&global.settings_path())
        .map_err(CliError::runtime)
}

pub(crate) fn drain_backend_events(client: &BackendClient, io: &CliIo<'_>) {
    for event in client.drain_events() {
        match event {
            BackendEvent::Ready { .. } => {}
            BackendEvent::Log { level, message, .. } => io.log(&level, &message),
            BackendEvent::Progress {
                task_id,
                kind,
                label,
                completed,
                total,
                speed,
                state,
                ..
            } => io.progress(
                task_id,
                kind.as_deref(),
                &label,
                completed,
                total,
                speed,
                &state,
            ),
            BackendEvent::Disconnected { message } => {
                io.log("error", &format!("与 ww-manager 的连接已断开：{message}"));
            }
            BackendEvent::ProtocolError { message, .. } => {
                io.log("warning", &format!("协议警告：{message}"));
            }
        }
    }
}

pub(crate) fn run_backend_op<T, F>(
    client: &BackendClient,
    io: &CliIo<'_>,
    cancel: Option<&AtomicBool>,
    task: F,
) -> Result<T, CliError>
where
    T: Send + 'static,
    F: FnOnce(BackendClient) -> T + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let worker_client = client.clone();
    let handle = thread::spawn(move || {
        let _ = tx.send(task(worker_client));
    });
    let mut cancel_sent = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(80)) {
            Ok(result) => {
                drain_backend_events(client, io);
                let _ = handle.join();
                return Ok(result);
            }
            Err(RecvTimeoutError::Timeout) => {
                drain_backend_events(client, io);
                if let Some(flag) = cancel
                    && flag.load(Ordering::Relaxed)
                    && !cancel_sent
                {
                    cancel_sent = true;
                    let cancel_client = client.clone();
                    thread::spawn(move || {
                        let _ = cancel_client.cancel();
                    });
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                drain_backend_events(client, io);
                let _ = handle.join();
                return Err(CliError::runtime("后台操作线程异常退出"));
            }
        }
    }
}

pub(crate) fn runtime_json(status: &runtime::RuntimeStatus) -> Value {
    json!({
        "proton_version": status.proton_version,
        "proton_dir": status.proton_dir.as_ref().map(|path| path.display().to_string()),
        "prefix_dir": status.prefix_dir.display().to_string(),
        "prefix_ready": status.prefix_ready,
        "game_dir": status.game_dir.as_ref().map(|path| path.display().to_string()),
        "game_exists": status.game_exists,
        "game_exe_exists": status.game_exe_exists,
    })
}

pub(crate) fn resource_json(resources: Option<&Value>) -> Result<Vec<Value>, CliError> {
    let Some(value) = resources else {
        return Ok(Vec::new());
    };
    let tiers = ResourceTier::from_values(value).map_err(CliError::runtime)?;
    Ok(tiers
        .into_iter()
        .map(|tier| {
            json!({
                "tier": tier.tier,
                "state": tier.state,
                "present": tier.present,
                "active": tier.active,
            })
        })
        .collect())
}

pub(crate) fn pack_json(status: &wallpaper::WallpaperPackStatus) -> Value {
    json!({
        "dir": status.dir.display().to_string(),
        "installed_count": status.installed_count,
        "total_count": status.total_count,
        "complete": status.complete,
        "total_bytes": status.total_bytes,
        "installed_bytes": status.installed_bytes,
    })
}

pub(crate) fn pending_json(pending: Option<transfer::DownloadCheckpoint>) -> Value {
    match pending {
        Some(checkpoint) => serde_json::to_value(checkpoint).unwrap_or(Value::Null),
        None => Value::Null,
    }
}

pub(crate) fn checkpoint_path(global: &Global) -> PathBuf {
    transfer::checkpoint_path_for(&global.settings_path())
}

pub(crate) fn load_pending(global: &Global) -> Option<transfer::DownloadCheckpoint> {
    transfer::load_pending_at(&checkpoint_path(global))
}

pub(crate) fn discard_pending(global: &Global) -> Result<(), String> {
    transfer::discard_pending_at(&checkpoint_path(global))
}

pub(crate) fn wallpaper_status_json(global: &Global, settings: &AppSettings) -> Value {
    let pack = wallpaper::status_at(&global.wallpaper_dir());
    let images = wallpaper::collect_custom_images(
        settings.custom_wallpaper_kind.as_deref(),
        settings.custom_wallpaper_path.as_deref(),
    );
    let available_keys = ops::available_wallpaper_keys_for(settings, &pack);
    json!({
        "source": settings.wallpaper_source,
        "selected_key": settings.wallpaper,
        "custom": {
            "kind": settings.custom_wallpaper_kind,
            "path": settings.custom_wallpaper_path,
            "image_count": images.len(),
            "images": images.iter().map(|image| image.name.clone()).collect::<Vec<_>>(),
        },
        "pack": pack_json(&pack),
        "available_keys": available_keys,
    })
}

pub(crate) fn parse_backend_config_value(raw: &str) -> Value {
    let trimmed = raw.trim();
    serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| Value::String(trimmed.to_string()))
}

pub(crate) fn require_yes(yes: bool, action: &str) -> Result<(), CliError> {
    if yes {
        Ok(())
    } else {
        Err(CliError::usage(format!("{action}需要显式 --yes 确认")))
    }
}
