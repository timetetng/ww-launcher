use std::fs;

use serde_json::{Value, json};
use ww_launcher::backend::BackendError;

use super::super::output::CliIo;
use super::super::support::{
    CancelToken, backend_error, checkpoint_path, configured_game_dir, discard_pending,
    load_pending, load_settings, pending_json, require_yes, resolve_game_dir, run_backend_op,
    spawn_backend,
};
use super::super::types::{CliError, GameCmd, Global};
use crate::model::{LogLookup, RealStatus, ResourceTier, UpdateCheck};
use crate::ops;
use crate::runtime;

fn ensure_game_dir_exists(game_dir: &std::path::Path) -> Result<(), CliError> {
    if !game_dir.is_dir() {
        return Err(CliError::runtime(format!(
            "游戏目录不存在：{}",
            game_dir.display()
        )));
    }
    Ok(())
}

pub(crate) fn execute_game(
    global: &Global,
    command: GameCmd,
    io: &CliIo<'_>,
) -> Result<Value, CliError> {
    match command {
        GameCmd::Launch { tier } => {
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else if tier.is_none() {
                spawn_backend().ok()
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let status = client.as_ref().and_then(|client| {
                client
                    .status(Some(&game_dir))
                    .ok()
                    .and_then(|value| RealStatus::from_value(&value).ok())
            });
            let game_version = status
                .as_ref()
                .and_then(|status| status.game_version.clone());
            let chosen_tier = if let Some(tier) = tier {
                Some(tier)
            } else if let Some(client) = client {
                let resources = client
                    .resource_list(&game_dir)
                    .ok()
                    .and_then(|value| ResourceTier::from_values(&value).ok());
                ops::launch_tier(status.as_ref(), resources.as_deref())
            } else {
                None
            };
            let info = runtime::launch_with_version(
                &settings,
                &game_dir,
                chosen_tier.as_deref(),
                game_version.as_deref(),
            )
            .map_err(CliError::runtime)?;
            Ok(json!({
                "pid": info.pid,
                "mode": info.mode,
                "program": info.program,
                "game_dir": info.game_dir.display().to_string(),
                "log_path": info.log_path.display().to_string(),
                "tier": info.tier,
            }))
        }
        GameCmd::Stop { yes } => {
            require_yes(yes, "停止游戏")?;
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let stopped = runtime::stop_game(&game_dir, &settings).map_err(CliError::runtime)?;
            Ok(json!({
                "stopped_processes": stopped,
                "game_dir": game_dir.display().to_string(),
            }))
        }
        GameCmd::Running => {
            let settings = load_settings(global);
            let client = if configured_game_dir(&settings, global).is_none() {
                Some(spawn_backend()?)
            } else {
                None
            };
            let game_dir = resolve_game_dir(&settings, global, client.as_ref())?;
            let running = runtime::game_running(&game_dir, &settings);
            Ok(json!({
                "running": running,
                "game_dir": game_dir.display().to_string(),
            }))
        }
        GameCmd::Log { tail } => {
            let path = runtime::game_log_path();
            let bytes = fs::read(&path).map_err(|error| {
                CliError::runtime(format!("无法读取游戏日志 {}：{error}", path.display()))
            })?;
            let content = String::from_utf8_lossy(&bytes);
            let lines: Vec<String> = content.lines().map(ToString::to_string).collect();
            let selected = match tail {
                Some(count) => {
                    let skip = lines.len().saturating_sub(count);
                    lines[skip..].to_vec()
                }
                None => lines,
            };
            Ok(json!({
                "path": path.display().to_string(),
                "lines": selected,
            }))
        }
        GameCmd::Gacha => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let value = client.log(&game_dir).map_err(backend_error)?;
            let lookup = LogLookup::from_value(&value).map_err(CliError::runtime)?;
            Ok(json!({
                "found": lookup.found,
                "url": lookup.url,
                "reason": lookup.reason,
            }))
        }
        GameCmd::Pending => {
            let pending = load_pending(global);
            Ok(json!({
                "pending": pending_json(pending),
                "path": checkpoint_path(global).display().to_string(),
            }))
        }
        GameCmd::DiscardPending { yes } => {
            require_yes(yes, "丢弃下载检查点")?;
            let had_pending = load_pending(global).is_some();
            discard_pending(global).map_err(CliError::runtime)?;
            Ok(json!({
                "discarded": true,
                "had_pending": had_pending,
                "path": checkpoint_path(global).display().to_string(),
            }))
        }
        GameCmd::Resume => {
            let pending =
                load_pending(global).ok_or_else(|| CliError::runtime("没有可继续的下载检查点"))?;
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let action = pending.action.clone();
            let target = pending.target.clone();
            let force_verify = pending.force_verify;
            let cache_mode = pending.cache_mode.clone();
            let task_action = action.clone();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                match task_action.as_str() {
                    "incremental-download" => {
                        client.incremental(&game_dir, "download", false, None, false)
                    }
                    "checkout" => match target.as_deref() {
                        Some(target) => client.checkout(
                            &game_dir,
                            target,
                            force_verify,
                            false,
                            cache_mode.as_deref(),
                        ),
                        None => Err(BackendError::Protocol(
                            "已保存的下载进度缺少目标服务器".into(),
                        )),
                    },
                    "sync" => client.sync(&game_dir, false, false, true),
                    _ => Err(BackendError::Protocol(
                        "已保存的下载类型不受支持，无法继续".into(),
                    )),
                }
            })?;
            let result = result.map_err(backend_error)?;
            let cleared = discard_pending(global).is_ok();
            Ok(json!({
                "action": action,
                "result": result,
                "pending_cleared": cleared,
            }))
        }
        GameCmd::Download {
            server,
            tier,
            force,
        } => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.download(&game_dir, &server, &tier, force)
            })?;
            result.map_err(backend_error)
        }
        GameCmd::Sync { new, recheck } => {
            let settings = load_settings(global);
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            let token = CancelToken::new();
            let result = run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                client.sync(&game_dir, false, new, recheck)
            })?;
            result.map_err(backend_error)
        }
        GameCmd::Update { check, yes } => {
            if !check && !yes {
                return Err(CliError::usage(
                    "game update 需要 --yes 确认（或使用 --check 仅检查）",
                ));
            }
            let settings = load_settings(global);
            if let Some(game_dir) = configured_game_dir(&settings, global) {
                ensure_game_dir_exists(&game_dir)?;
            }
            let client = spawn_backend()?;
            let game_dir = resolve_game_dir(&settings, global, Some(&client))?;
            ensure_game_dir_exists(&game_dir)?;
            let check_value = client
                .check_updates(Some(&game_dir))
                .map_err(backend_error)?;
            let update = UpdateCheck::from_value(&check_value).map_err(CliError::runtime)?;
            let now = ops::unix_now();
            let decision = ops::game_update_plan(&update, now);
            let summary = json!({
                "update_available": update.game_update_available,
                "latest_version": update.game_latest_version,
                "package_cached": update.game_update_cached,
                "predownload_enabled": update.game_update_predownload,
                "release_kind": update.game_update_release_kind,
                "apply_policy": update.game_update_apply_policy,
                "maintenance_end_unix": update.maintenance_end,
                "status": match decision {
                    ops::GameUpdateDecision::NotAvailable => "up_to_date",
                    ops::GameUpdateDecision::Waiting => "waiting",
                    ops::GameUpdateDecision::Run(_) => "ready",
                },
                "action": match decision {
                    ops::GameUpdateDecision::Run(plan) => Some(plan.action()),
                    _ => None,
                },
            });
            if check {
                return Ok(summary);
            }
            let plan = match decision {
                ops::GameUpdateDecision::NotAvailable => {
                    let mut value = summary;
                    value["status"] = json!("up_to_date");
                    return Ok(value);
                }
                ops::GameUpdateDecision::Waiting => {
                    let mut value = summary;
                    value["status"] = json!("waiting");
                    return Ok(value);
                }
                ops::GameUpdateDecision::Run(plan) => plan,
            };
            let token = CancelToken::new();
            let (action, result) =
                run_backend_op(&client, io, Some(token.flag().as_ref()), move |client| {
                    ops::execute_game_update(&client, &game_dir, plan)
                })?;
            let result = result.map_err(backend_error)?;
            Ok(json!({
                "status": "done",
                "action": action,
                "latest_version": update.game_latest_version,
                "result": result,
            }))
        }
    }
}
