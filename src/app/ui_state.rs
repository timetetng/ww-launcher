use super::*;

impl LauncherView {
    pub fn activity_engaged(&self) -> bool {
        self.cancel_available()
            || self.launching
            || self.stopping_game
            || self.tool_updating
            || self.log_busy
            || self.resume_busy
            || self.progress.is_some()
    }

    pub fn clear_activity(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        self.activity_error = false;
        self.activity_visible_until = None;
        self.activity_leaving_until = None;
        self.activity_hidden = true;
        self.activity_anim_seq = self.activity_anim_seq.wrapping_add(1);
        cx.notify();
    }

    pub fn push_log(&mut self, _source: &'static str, level: &str, message: impl Into<String>) {
        let message = message.into();
        let message = message.trim();
        if message.is_empty() {
            return;
        }
        let tone = log_tone(level, message);
        let was_hidden = self.activity_hidden || self.logs.is_empty();
        if tone == LogTone::Error {
            self.activity_error = true;
        } else if tone == LogTone::Success {
            self.activity_error = false;
        } else if self.activity_error
            && self
                .logs
                .back()
                .is_some_and(|log| log.tone == LogTone::Error)
        {
            self.activity_error = false;
        }
        self.activity_visible_until = None;
        self.activity_leaving_until = None;
        self.activity_hidden = false;
        if was_hidden {
            self.activity_anim_seq = self.activity_anim_seq.wrapping_add(1);
        }
        self.last_log = Some(message.to_string());
        self.logs.push_back(LogLine {
            message: message.to_string(),
            time: clock_time(),
            tone,
        });
        while self.logs.len() > 24 {
            self.logs.pop_front();
        }
    }

    pub fn cancel_available(&self) -> bool {
        self.wallpaper_busy
            || self.setup_running
            || self.resume_busy
            || (self.backend.is_some()
                && (self.game_job.is_some()
                    || self.checkout_busy
                    || self.tier_busy.is_some()
                    || self.incremental_busy.is_some()))
    }

    pub fn request_cancel(&mut self, cx: &mut Context<Self>) {
        if self.cancel_requested {
            return;
        }
        if self.setup_running {
            self.cancel_setup(cx);
            return;
        }
        if self.wallpaper_busy {
            self.cancel_requested = true;
            self.wallpaper_cancel.store(true, Ordering::SeqCst);
            self.push_log("launcher", "info", "正在请求取消拉取壁纸包…");
            cx.notify();
            return;
        }
        let Some(client) = self.backend.clone() else {
            return;
        };
        self.cancel_requested = true;
        self.push_log("launcher", "info", "正在请求取消当前任务…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.cancel();
            let _ = tx.send(UiMessage::Cancel(result));
        });
        cx.notify();
    }

    pub fn wave_active(&self) -> bool {
        self.wave_motion_allowed()
            && (self.progress.is_some()
                || self.setup_running
                || self.wallpaper_busy
                || self.stats_icons_busy
                || self.icons_full_busy)
    }

    pub fn wave_motion_allowed(&self) -> bool {
        self.settings.wave_motion && !self.settings.reduce_motion
    }

    pub fn progress_style(&self) -> ProgressStyle {
        if self.settings.progress_style == "water" {
            ProgressStyle::WaterFill
        } else {
            ProgressStyle::MaterialLine
        }
    }

    pub fn effective_progress(&self) -> Option<ProgressView> {
        if let Some(progress) = &self.progress {
            return Some(progress.clone());
        }
        if self.resume_busy
            && let Some(pending) = &self.pending_download
        {
            let total =
                (pending.progress.total_bytes > 0).then_some(pending.progress.total_bytes as f64);
            return Some(ProgressView {
                kind: None,
                label: pending.label.clone(),
                completed: pending.progress.completed_bytes as f64,
                total,
                speed: Some(0.0),
                seq: u64::MAX,
                file: pending.progress.file.clone(),
                action: Some(pending.action.clone()),
                downloading: Some(true),
            });
        }
        let label = if cfg!(windows) {
            "检查 Windows 运行环境"
        } else {
            "安装 Linux 运行环境"
        };
        self.setup_running
            .then(|| ProgressView::indeterminate(label))
    }

    pub fn clear_progress(&mut self) {
        self.progress = None;
        self.progress_tasks.clear();
        self.progress_seen_overall = false;
        self.progress_seq = 0;
    }

    pub(super) fn pick_progress(&self) -> Option<ProgressView> {
        if self.progress_seen_overall {
            return self
                .progress_tasks
                .values()
                .filter(|task| task.is_overall())
                .max_by_key(|task| task.seq)
                .cloned();
        }
        self.progress_tasks
            .values()
            .filter(|task| !task.is_stage_group())
            .max_by(|a, b| {
                a.total
                    .unwrap_or(-1.0)
                    .total_cmp(&b.total.unwrap_or(-1.0))
                    .then_with(|| a.seq.cmp(&b.seq))
            })
            .cloned()
    }

    pub fn step_wallpaper(&mut self, step: isize) {
        let len = self.order.len() as isize;
        if len == 0 {
            return;
        }
        let previous = self.current;
        self.order_pos = (self.order_pos as isize + step).rem_euclid(len) as usize;
        if self.order_pos == 0 {
            shuffle(&mut self.order);
            if self.order.len() > 1 && self.order[0] == previous {
                self.order.swap(0, 1);
            }
        }
        self.current = self.order[self.order_pos];
        self.idle_secs = 0;
        self.settings.wallpaper = self.current_wallpaper_key();
        let _ = self.settings.save();
        self.ensure_current_palette();
    }

    pub fn set_toast(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast_seq += 1;
        self.toast = Some(Toast {
            message: message.into(),
            kind,
            expires: Instant::now() + TOAST_DURATION,
        });
    }

    pub fn notify_ok(&mut self, message: impl Into<String>) {
        self.set_toast(message, ToastKind::Success);
    }

    pub fn notify_error(&mut self, message: impl Into<String>) {
        self.set_toast(message, ToastKind::Error);
    }

    pub fn notify_error_from(&mut self, error: &BackendError) {
        let message = friendly_error(error);
        self.notify_error(message);
    }

    pub fn effective_path(&self) -> Option<PathBuf> {
        crate::model::game_path_from(&self.settings, self.config.as_ref())
    }

    pub fn path_required(&mut self) -> Option<PathBuf> {
        let path = self.effective_path();
        if path.is_none() {
            self.notify_error("请先在设置或安装引导中选择游戏目录");
        }
        path
    }

    pub fn open_modal(&mut self, modal: Modal, cx: &mut Context<Self>) {
        self.modal = modal;
        self.tier_open = false;
        self.nav_menu_open = false;
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        let previous = self.page;
        let animate =
            previous != page && self.settings.tab_animation && !self.settings.reduce_motion;
        self.page = page;
        self.nav_menu_open = false;
        if animate {
            self.previous_page = Some(previous);
            self.page_anim_seq += 1;
            let seq = self.page_anim_seq;
            let timeout = motion::page_timeout_ms(self.settings.tab_animation_speed);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(timeout))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.page_anim_seq == seq {
                        this.previous_page = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.previous_page = None;
        }
        self.tier_open = false;
        match page {
            Page::Home => {
                self.refresh_status(cx);
                if self.stats.is_none() {
                    self.refresh_stats(cx);
                }
            }
            Page::Install => {
                self.refresh_setup(cx);
                self.refresh_resources(cx);
            }
            Page::Clean => self.refresh_clean(cx),
            Page::Stats => {
                self.refresh_stats(cx);
                self.maybe_auto_sync_kurobbs(cx);
            }
            Page::Settings => {
                self.refresh_kurobbs_config(cx);
                self.refresh_config(cx);
                self.icons_summary = Some(crate::ui_assets::icon_cache_summary());
            }
        }
        cx.notify();
    }

    pub fn select_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.settings_tab == tab {
            return;
        }
        let previous = self.settings_tab;
        let animate = self.settings.tab_animation && !self.settings.reduce_motion;
        self.settings_tab = tab;
        if tab == SettingsTab::Maintenance {
            self.icons_summary = Some(crate::ui_assets::icon_cache_summary());
        }
        if animate {
            self.previous_settings_tab = Some(previous);
            self.settings_tab_anim_seq += 1;
            let seq = self.settings_tab_anim_seq;
            let timeout = motion::page_timeout_ms(self.settings.tab_animation_speed);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(timeout))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.settings_tab_anim_seq == seq {
                        this.previous_settings_tab = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.previous_settings_tab = None;
        }
        if tab == SettingsTab::Kurobbs {
            self.refresh_kurobbs_config(cx);
            let has_token = self
                .kurobbs_login
                .config
                .as_ref()
                .is_some_and(|config| config.has_token());
            if has_token
                && self.kurobbs_login.accounts.is_empty()
                && !self.kurobbs_login.accounts_busy
            {
                self.refresh_kurobbs_accounts(cx);
            }
        }
        cx.notify();
    }

    pub fn progress_title(&self, progress: &ProgressView) -> String {
        if progress.label == "Total Download" {
            if let Some(job) = &self.game_job {
                return job.clone();
            }
            if self.setup_running {
                return if cfg!(windows) {
                    "正在检查 Windows 运行环境".into()
                } else {
                    "正在安装 Linux 运行环境".into()
                };
            }
            return if self
                .update_check
                .as_ref()
                .is_some_and(|check| check.game_update_release_kind == "patch")
            {
                "版本补丁下载".into()
            } else {
                "下载更新".into()
            };
        }
        progress.label.clone()
    }

    pub fn cancel_action_label(&self, progress: &ProgressView) -> &'static str {
        match progress.action.as_deref() {
            Some("resource-tier" | "checkout" | "resource") => "取消切换",
            Some("incremental-apply" | "apply") => "取消应用",
            _ if self.checkout_busy || self.tier_busy.is_some() => "取消切换",
            _ if self.incremental_busy.as_deref() == Some("apply") => "取消应用",
            _ => "取消下载",
        }
    }
}
