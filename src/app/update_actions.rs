use super::background::spawn_status;
use super::*;

impl LauncherView {
    pub fn plan_is_predownload(&self) -> bool {
        if !self.update_plan.available || !self.update_plan.ready {
            return false;
        }
        if let Some(check) = &self.update_check
            && check.game_update_available
            && check.game_latest_version.as_deref()
                == Some(self.update_plan.target_version.as_str())
        {
            return match check.game_update_apply_policy.as_str() {
                APPLY_POLICY_WAIT => true,
                APPLY_POLICY_IMMEDIATE => false,
                "" => self.update_plan.predownload && check.game_update_predownload,
                _ => false,
            };
        }
        if !self.update_plan.predownload {
            return self.update_plan.apply_policy == APPLY_POLICY_WAIT;
        }
        if !self.update_plan.apply_policy.is_empty() {
            return self.update_plan.apply_policy == APPLY_POLICY_WAIT;
        }
        true
    }

    pub fn refresh_update_plan_state(&mut self) -> bool {
        let plan = self
            .effective_path()
            .map(|path| transfer::read_update_plan(&path))
            .unwrap_or_default();
        let identity = if plan.available {
            format!(
                "{}|{}|{}|{}|{}|{}",
                plan.server,
                plan.tier,
                plan.target_version,
                plan.predownload,
                plan.release_kind,
                plan.apply_policy
            )
        } else {
            String::new()
        };
        let mut dirty = false;
        if identity != self.plan_identity {
            self.plan_identity = identity;
            self.plan_dismissed = false;
            self.plan_auto_apply_attempted = false;
            dirty = true;
        }
        if plan != self.update_plan {
            self.update_plan = plan;
            dirty = true;
        }
        dirty
    }

    pub(super) fn active_resume_spec(
        &self,
    ) -> Option<(String, String, Option<String>, Option<String>, bool)> {
        if self.resume_busy
            && let Some(pending) = &self.pending_download
        {
            return Some((
                pending.action.clone(),
                pending.label.clone(),
                pending.target.clone(),
                pending.cache_mode.clone(),
                pending.force_verify,
            ));
        }
        if let Some(action) = self.incremental_busy.as_deref()
            && matches!(action, "download" | "update")
        {
            return Some((
                "incremental-download".into(),
                "下载更新".into(),
                None,
                None,
                false,
            ));
        }
        if self.checkout_busy {
            let target = self.checkout_target.clone();
            let label = target
                .as_deref()
                .and_then(|key| {
                    self.servers
                        .iter()
                        .find(|server| server.key == key)
                        .map(|server| format!("切换到{}", server.name))
                })
                .unwrap_or_else(|| "服务器切换".into());
            return Some(("checkout".into(), label, target, None, false));
        }
        if self.game_job_kind == Some("sync") {
            return Some((
                "sync".into(),
                "校验修复与文件下载".into(),
                None,
                None,
                false,
            ));
        }
        None
    }

    pub(super) fn update_checkpoint_from_progress(&mut self, progress: &ProgressView) {
        let Some((action, label, target, cache_mode, force_verify)) = self.active_resume_spec()
        else {
            return;
        };
        if matches!(
            progress.kind.as_deref(),
            Some("overall" | "stage_overall" | "stage_group")
        ) {
            if self.incremental_busy.as_deref() == Some("update") {
                self.clear_pending_if_action("incremental-download");
            }
            return;
        }
        if progress.is_processing() {
            return;
        }
        let has_transfer = progress.completed > 0.0
            || progress.total.unwrap_or(0.0) > 0.0
            || progress.speed.unwrap_or(0.0) > 0.0
            || progress.file.is_some();
        if !has_transfer {
            return;
        }
        let now = Instant::now();
        if self
            .last_checkpoint_save
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(650))
        {
            return;
        }
        self.last_checkpoint_save = Some(now);
        let total_bytes = progress.total.unwrap_or(0.0).max(0.0).round() as u64;
        let completed_bytes = progress.completed.max(0.0).round() as u64;
        let completed_bytes = completed_bytes.min(total_bytes.max(completed_bytes));
        let percent = if total_bytes > 0 {
            (completed_bytes as f64 / total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let downloading = !progress.is_processing();
        let speed_bps = if downloading {
            progress.speed.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
        let eta_seconds = if speed_bps > 1.0 && total_bytes > completed_bytes {
            Some((total_bytes - completed_bytes) as f64 / speed_bps)
        } else {
            None
        };
        let now_ms = transfer::now_ms();
        let checkpoint = DownloadCheckpoint {
            schema: 1,
            action,
            label: label.clone(),
            target,
            cache_mode,
            force_verify,
            paused: false,
            progress: TransferProgress {
                action: String::new(),
                label,
                completed_bytes,
                total_bytes,
                speed_bps,
                percent,
                eta_seconds,
                file: progress.file.clone(),
                downloading,
                indeterminate: total_bytes == 0,
                updated_at_ms: now_ms,
            },
            saved_at_ms: now_ms,
        };
        let mut checkpoint = checkpoint;
        checkpoint.progress.action = checkpoint.action.clone();
        if transfer::save_pending(&checkpoint).is_ok() {
            self.pending_download = Some(checkpoint);
        }
    }

    pub(super) fn clear_pending_download(&mut self) {
        self.pending_download = None;
        self.resume_prompt_open = false;
        let _ = transfer::discard_pending();
    }

    pub(super) fn clear_pending_if_action(&mut self, action: &str) {
        if self
            .pending_download
            .as_ref()
            .is_some_and(|pending| pending.action == action)
        {
            self.clear_pending_download();
        }
    }

    pub(super) fn reload_pending_download(&mut self) {
        self.pending_download = transfer::load_pending();
        self.resume_prompt_open = self.pending_download.is_some();
    }

    pub fn resume_later(&mut self, cx: &mut Context<Self>) {
        self.resume_prompt_open = false;
        cx.notify();
    }

    pub fn discard_pending_download(&mut self, cx: &mut Context<Self>) {
        if self.resume_busy {
            return;
        }
        match transfer::discard_pending() {
            Ok(()) => {
                self.pending_download = None;
                self.resume_prompt_open = false;
                self.notify_ok("已丢弃上次保存的下载进度");
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn resume_pending_download(&mut self, cx: &mut Context<Self>) {
        if self.resume_busy {
            return;
        }
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        let Some(pending) = self.pending_download.clone() else {
            return;
        };
        self.resume_busy = true;
        self.resume_prompt_open = false;
        self.cancel_requested = false;
        self.last_checkpoint_save = None;
        self.push_log("download", "info", "正在继续上次未完成的下载…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = match pending.action.as_str() {
                "incremental-download" => client.incremental(&path, "download", false, None, false),
                "checkout" => match pending.target.as_deref() {
                    Some(target) => client.checkout(
                        &path,
                        target,
                        pending.force_verify,
                        false,
                        pending.cache_mode.as_deref(),
                    ),
                    None => Err(BackendError::Protocol(
                        "已保存的下载进度缺少目标服务器".into(),
                    )),
                },
                "sync" => client.sync(&path, false, false, true),
                _ => Err(BackendError::Protocol(
                    "已保存的下载类型不受支持，无法继续".into(),
                )),
            };
            let _ = tx.send(UiMessage::ResumeDownload(result));
        });
        cx.notify();
    }

    pub fn install_ready_plan(&mut self, cx: &mut Context<Self>) {
        if self.incremental_busy.is_some() || self.game_job.is_some() {
            return;
        }
        if self.game_running || self.launching || self.stopping_game {
            self.notify_error("请先关闭游戏，再安装更新");
            cx.notify();
            return;
        }
        if !self.update_plan.available || !self.update_plan.ready {
            return;
        }
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        self.incremental_busy = Some("apply".into());
        self.cancel_requested = false;
        self.last_checkpoint_save = None;
        self.push_log("download", "info", "正在安装已下载的更新…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.incremental(&path, "apply", false, None, true);
            let _ = tx.send(UiMessage::Incremental {
                action: "apply".into(),
                result,
            });
        });
        cx.notify();
    }

    pub fn plan_later(&mut self, cx: &mut Context<Self>) {
        self.plan_dismissed = true;
        self.notify_ok("已稍后安装，更新内容仍保留在本机");
        cx.notify();
    }

    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            self.status_busy = false;
            cx.notify();
            return;
        };
        if self.status_busy {
            return;
        }
        self.status_busy = true;
        spawn_status(client, self.ui_tx.clone(), self.effective_path());
        cx.notify();
    }

    pub fn check_updates(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.update_check_busy {
            return;
        }
        self.update_check_busy = true;
        self.last_update_check = Some(Instant::now());
        let path = self.effective_path();
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.check_updates(path.as_deref());
            let _ = tx.send(UiMessage::UpdateCheck(result));
        });
        cx.notify();
    }

    pub fn check_updates_manual(&mut self, cx: &mut Context<Self>) {
        if self.backend.is_none() {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        }
        if self.update_check_busy {
            return;
        }
        self.manual_update_check = true;
        self.check_updates(cx);
    }

    pub(crate) fn game_update_should_apply(&self) -> bool {
        let Some(check) = &self.update_check else {
            return false;
        };
        crate::ops::game_update_should_apply(check, crate::ops::unix_now())
    }

    pub(crate) fn game_update_offer(&self) -> Option<(String, String)> {
        let check = self.update_check.as_ref()?;
        if !check.game_update_available {
            return None;
        }
        let version = check
            .game_latest_version
            .clone()
            .unwrap_or_else(|| "新版本".into());
        let apply_now = self.game_update_should_apply();
        let hint = if check.game_update_cached {
            if !apply_now {
                "已合并，待维护结束"
            } else if self.update_plan.available
                && self.update_plan.ready
                && !self.plan_is_predownload()
            {
                if self.plan_auto_apply_attempted {
                    "已下载，点击重试应用"
                } else {
                    "更新已下载，准备应用"
                }
            } else {
                "已合并，点击应用"
            }
        } else if apply_now {
            "点击下载并更新"
        } else {
            "下载合并，维护后应用"
        };
        Some((version, hint.to_string()))
    }

    pub fn start_game_update(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.incremental_busy.is_some() || self.game_job.is_some() {
            return;
        }
        let Some(check) = self.update_check.clone() else {
            self.check_updates(cx);
            return;
        };
        let plan = match crate::ops::game_update_plan(&check, crate::ops::unix_now()) {
            crate::ops::GameUpdateDecision::NotAvailable => return,
            crate::ops::GameUpdateDecision::Waiting => {
                self.notify_ok("更新包已合并，等待维护结束后再点击应用");
                cx.notify();
                return;
            }
            crate::ops::GameUpdateDecision::Run(plan) => plan,
        };
        self.incremental_busy = Some(plan.action().to_string());
        self.last_checkpoint_save = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let (action, result) = crate::ops::execute_game_update(&client, &path, plan);
            let _ = tx.send(UiMessage::Incremental { action, result });
        });
        cx.notify();
    }
}
