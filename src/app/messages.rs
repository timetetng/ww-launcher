use super::background::spawn_game_log_tail;
use super::*;

impl LauncherView {
    pub fn apply_ui_message(&mut self, message: UiMessage, cx: &mut Context<Self>) {
        match message {
            UiMessage::Status(result) => {
                self.status_busy = false;
                match result {
                    Ok(value) => match RealStatus::from_value(&value) {
                        Ok(mut status) => {
                            if let Some(check) = &self.update_check {
                                if check.tool_update_available {
                                    status.update_available = true;
                                }
                                if check.latest_tool_version.is_some() {
                                    status.latest_tool_version = check.latest_tool_version.clone();
                                }
                                if status.tool_version.is_none() {
                                    status.tool_version = check.tool_version.clone();
                                }
                            }
                            if let Some(key) = status.server.as_deref()
                                && let Some(index) =
                                    self.servers.iter().position(|server| server.key == key)
                            {
                                self.selected_server = index;
                                self.servers[index].version =
                                    status.game_version.clone().unwrap_or_else(|| "—".into());
                            }
                            if let Some(active) = &status.active_tier
                                && let Some(index) = crate::model::tier_index(active)
                            {
                                self.tier_index = index;
                            }
                            self.backend_error = None;
                            self.status = Some(status);
                            if self.resources.is_none() && self.effective_path().is_some() {
                                self.refresh_resources(cx);
                            }
                        }
                        Err(error) => {
                            self.status = None;
                            self.notify_error(format!("状态响应异常：{error}"));
                        }
                    },
                    Err(error) => {
                        self.status = None;
                        self.backend_error = Some(friendly_error(&error));
                        if let BackendError::Disconnected { .. } = &error {
                            self.backend = None;
                        }
                    }
                }
            }
            UiMessage::Config(result) => {
                self.config_busy = false;
                match result {
                    Ok(value) => match ConfigSnapshot::from_value(&value) {
                        Ok(snapshot) => {
                            self.config = Some(snapshot);
                            self.refresh_setup(cx);
                            if self.effective_path().is_some() {
                                if self.resources.is_none() {
                                    self.refresh_resources(cx);
                                }
                                if self.page == Page::Clean && self.clean_categories.is_none() {
                                    self.refresh_clean(cx);
                                }
                                if self.last_gacha_auto_sync.is_none() {
                                    self.auto_sync_gacha(cx);
                                }
                            }
                        }
                        Err(error) => self.notify_error(format!("配置响应异常：{error}")),
                    },
                    Err(error) => self.notify_error_from(&error),
                }
            }
            UiMessage::Resources(result) => {
                self.resources_busy = false;
                match result {
                    Ok(value) => match ResourceTier::from_values(&value) {
                        Ok(rows) => self.resources = Some(rows),
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => {
                        if self.page == Page::Install {
                            self.resources = None;
                        }
                        self.notify_error_from(&error);
                    }
                }
            }
            UiMessage::Clean(result) => {
                self.clean_busy = false;
                match result {
                    Ok(value) => match crate::model::parse_clean_categories(&value) {
                        Ok(categories) => {
                            let valid: Vec<&str> = categories
                                .iter()
                                .flat_map(|category| category.targets.iter())
                                .filter(|target| !target.empty && target.blocked.is_none())
                                .map(|target| target.key.as_str())
                                .collect();
                            self.selected_clean
                                .retain(|key| valid.iter().any(|valid| *valid == key));
                            self.clean_categories = Some(categories);
                        }
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => {
                        self.clean_categories = None;
                        self.notify_error_from(&error);
                    }
                }
            }
            UiMessage::CleanDone(result) => {
                self.clean_busy = false;
                match result {
                    Ok(_) => {
                        self.notify_ok("清理完成");
                        self.selected_clean.clear();
                    }
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_clean(cx);
                self.refresh_status(cx);
            }
            UiMessage::Stats(snapshot) => {
                self.stats_busy = false;
                let requests = crate::home::icon_requests_for_snapshot(&snapshot);
                self.stats = Some(snapshot);
                if !self.stats_icons_busy && !self.icons_full_busy && !requests.is_empty() {
                    let pending =
                        crate::ui_assets::ensure_icons_for_ui(requests, self.ui_tx.clone());
                    self.stats_icons_busy = !pending.is_empty();
                    if self.stats_icons_busy {
                        self.icons_progress = None;
                    }
                }
                if self.stats_reload_pending {
                    self.stats_reload_pending = false;
                    self.refresh_stats(cx);
                }
                cx.notify();
            }
            UiMessage::KurobbsSync { manual, result } => {
                self.stats_sync_busy = false;
                match result {
                    Ok(()) => {
                        if manual {
                            self.push_log("kurobbs", "success", "库街区战绩已同步");
                            self.notify_ok("库街区战绩已同步");
                        } else {
                            self.push_log("kurobbs", "success", "库街区战绩已自动同步");
                        }
                        self.icons_summary = Some(crate::ui_assets::icon_cache_summary());
                    }
                    Err(error) => {
                        if manual {
                            self.push_log("kurobbs", "error", format!("同步库街区失败：{error}"));
                            self.notify_error(format!("同步库街区失败：{error}"));
                        } else {
                            self.push_log(
                                "kurobbs",
                                "error",
                                format!("自动同步库街区失败：{error}"),
                            );
                        }
                    }
                }
                self.refresh_stats(cx);
            }
            UiMessage::IconsProgress { done, total } => {
                self.icons_progress = Some(crate::ui_assets::IconProgress { done, total });
                cx.notify();
            }
            UiMessage::IconsSynced(outcome) => {
                let was_full = self.icons_full_busy;
                self.stats_icons_busy = false;
                self.icons_full_busy = false;
                self.icons_progress = None;
                self.icons_summary = Some(crate::ui_assets::icon_cache_summary());
                if !outcome.ready.is_empty() {
                    self.push_log(
                        "assets",
                        "info",
                        format!("图标缓存已更新 {} 个", outcome.ready.len()),
                    );
                }
                if !outcome.failed.is_empty() {
                    self.push_log(
                        "assets",
                        "warning",
                        format!("图标下载失败：{}", outcome.failed.join("、")),
                    );
                }
                if was_full {
                    let message = describe_icons_outcome(&outcome);
                    if outcome.manifest_error.is_some() || !outcome.failed.is_empty() {
                        self.notify_error(message.clone());
                    } else {
                        self.notify_ok("图标资源校验完成");
                    }
                    self.icons_result = Some(message);
                }
                cx.notify();
            }
            UiMessage::KurobbsSignIn { manual, result } => {
                self.stats_sign_in_busy = false;
                match result {
                    Ok(()) => {
                        if manual {
                            self.push_log("kurobbs", "success", "库街区签到完成");
                            self.notify_ok("库街区签到完成");
                        }
                        self.refresh_stats(cx);
                    }
                    Err(error) => {
                        if manual {
                            self.push_log("kurobbs", "error", format!("签到失败：{error}"));
                            self.notify_error(format!("签到失败：{error}"));
                        }
                    }
                }
                self.flush_pending_kurobbs_auto_sync(cx);
            }
            UiMessage::KurobbsAccounts { seq, result } => {
                if seq != self.kurobbs_login.accounts_seq {
                    return;
                }
                self.kurobbs_login.accounts_busy = false;
                match result {
                    Ok((token, roles)) => {
                        if let Err(error) = self.apply_kurobbs_accounts(&token, roles, cx) {
                            self.kurobbs_login.accounts_error = Some(error);
                        }
                    }
                    Err(error) => {
                        self.kurobbs_login.accounts_error = Some(error);
                    }
                }
            }
            UiMessage::KurobbsLoginReady { seq, url } => {
                if seq != self.kurobbs_login.web_seq || !self.kurobbs_login.web_busy {
                    return;
                }
                self.kurobbs_login.web_url = Some(url.clone());
                if let Err(error) = crate::app::open_kurobbs_login_url(&url) {
                    self.notify_error(format!("无法打开浏览器：{error}"));
                }
            }
            UiMessage::KurobbsLoginDone { seq, result } => {
                if seq != self.kurobbs_login.web_seq || !self.kurobbs_login.web_busy {
                    return;
                }
                self.kurobbs_login.web_busy = false;
                self.kurobbs_login.web_url = None;
                match result {
                    Ok(token) => {
                        match ww_launcher::kurobbs::login::save_token(
                            &ww_launcher::kurobbs::config::config_path(
                                &crate::model::settings_path(),
                            ),
                            &token,
                        ) {
                            Ok(config) => {
                                self.apply_saved_kurobbs_token(config, "库街区登录成功", cx);
                            }
                            Err(error) => {
                                self.kurobbs_login.config_error = Some(error.clone());
                                self.notify_error(format!("保存库街区登录失败：{error}"));
                            }
                        }
                    }
                    Err(error) if error == ww_launcher::kurobbs::login::LOGIN_CANCELLED => {
                        self.notify_ok("已取消库街区登录");
                    }
                    Err(error) => self.notify_error(format!("库街区登录失败：{error}")),
                }
                cx.notify();
            }
            UiMessage::KurobbsTokenValidated { token, result } => {
                self.kurobbs_login.token_save_busy = false;
                match result {
                    Ok(()) => {
                        match ww_launcher::kurobbs::login::save_token(
                            &ww_launcher::kurobbs::config::config_path(
                                &crate::model::settings_path(),
                            ),
                            &token,
                        ) {
                            Ok(config) => {
                                self.apply_saved_kurobbs_token(config, "token 已保存", cx);
                            }
                            Err(error) => self.notify_error(format!("保存 token 失败：{error}")),
                        }
                    }
                    Err(error) => self.notify_error(format!("token 校验失败：{error}")),
                }
                cx.notify();
            }
            UiMessage::GachaSync { manual, result } => {
                self.gacha_sync_busy = false;
                match result {
                    Ok(Some(outcome)) => {
                        let message = format!(
                            "抽卡记录同步完成：新增 {} 抽，共 {} 抽",
                            outcome.added, outcome.total
                        );
                        self.set_gacha_message(true, message.clone());
                        self.push_log("gacha", "success", message.clone());
                        if manual {
                            self.notify_ok(message);
                        }
                        self.refresh_stats(cx);
                    }
                    Ok(None) => {
                        if manual {
                            let message = "没有发现新的抽卡链接".to_string();
                            self.set_gacha_message(true, message.clone());
                            self.notify_ok(message);
                        }
                    }
                    Err(error) => {
                        let message = format!("抽卡同步失败：{error}");
                        self.set_gacha_message(false, message.clone());
                        self.push_log(
                            "gacha",
                            if manual { "error" } else { "warning" },
                            message.clone(),
                        );
                        if manual {
                            self.notify_error(message);
                        }
                    }
                }
                cx.notify();
            }
            UiMessage::GachaImport(result) => {
                self.gacha_pick_busy = false;
                match result {
                    Ok(Some(outcome)) => {
                        let message = format!(
                            "导入成功（{}）：新增 {} 抽，共 {} 抽",
                            outcome.format.as_str(),
                            outcome.added,
                            outcome.total
                        );
                        self.set_gacha_message(true, message.clone());
                        self.push_log("gacha", "success", message.clone());
                        self.notify_ok(message);
                        self.refresh_stats(cx);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        let message = format!("导入抽卡记录失败：{error}");
                        self.set_gacha_message(false, message.clone());
                        self.push_log("gacha", "error", message.clone());
                        self.notify_error(message);
                    }
                }
                cx.notify();
            }
            UiMessage::RuntimeLog(line) => {
                self.push_log("runtime", "info", line);
            }
            UiMessage::GameLog(line) => {
                if !game_log_is_noise(&line) {
                    self.push_log("game", "info", line);
                }
            }
            UiMessage::Cancel(result) => match result {
                Ok(value) => {
                    let cancelled = value
                        .get("cancelled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if cancelled {
                        self.push_log("launcher", "info", "已请求取消，等待后端停止任务…");
                    } else {
                        self.cancel_requested = false;
                        self.push_log("launcher", "info", "当前没有正在执行的可取消任务");
                    }
                }
                Err(error) => {
                    self.cancel_requested = false;
                    self.push_log("launcher", "error", format!("取消失败：{error}"));
                }
            },
            UiMessage::SetupDone(result) => {
                self.setup_running = false;
                self.setup_cancel.store(false, Ordering::SeqCst);
                self.clear_progress();
                match result {
                    Ok(outcome) => {
                        if let Some(version) = &outcome.proton_version {
                            let proton_dir = outcome
                                .proton_dir
                                .as_ref()
                                .map(|path| path.display().to_string())
                                .unwrap_or_default();
                            self.last_log = Some(format!(
                                "dwproton {version} 已就绪：{proton_dir} · prefix {}",
                                outcome.prefix_dir.display()
                            ));
                        }
                        self.notify_ok(if cfg!(windows) {
                            "Windows 运行环境检查完成"
                        } else {
                            "Linux 运行环境安装完成"
                        });
                    }
                    Err(error) if error == "已取消" => {
                        self.last_log = Some("已取消运行环境检查".into());
                        self.push_log("runtime", "warning", "已取消运行环境检查");
                    }
                    Err(error) => {
                        self.last_log = Some(error.clone());
                        self.notify_error(error);
                    }
                }
                self.refresh_setup(cx);
                self.refresh_config(cx);
                self.refresh_status(cx);
                self.refresh_resources(cx);
            }
            UiMessage::Launch(result) => match result {
                Ok(info) => {
                    self.launching = true;
                    self.game_launch_started = Some(Instant::now());
                    self.push_log(
                        "launcher",
                        "info",
                        format!(
                            "游戏已启动（PID {}，{}：{}，档位 {}，目录 {}，日志 {}）",
                            info.pid,
                            info.mode,
                            info.program,
                            info.tier.as_deref().unwrap_or("未设置"),
                            info.game_dir.display(),
                            info.log_path.display()
                        ),
                    );
                    spawn_game_log_tail(info.log_path.clone(), info.pid, self.ui_tx.clone());
                    self.notify_ok("正在启动游戏");
                }
                Err(error) => {
                    self.launching = false;
                    self.game_launch_started = None;
                    self.push_log("launcher", "error", error.clone());
                    self.notify_error(error);
                }
            },
            UiMessage::GameStop(result) => {
                self.stopping_game = false;
                match result {
                    Ok(count) => {
                        self.game_running = false;
                        self.launching = false;
                        self.game_launch_started = None;
                        self.push_log("launcher", "info", format!("已关闭游戏进程（{count} 个）"));
                        self.notify_ok(format!("已关闭游戏进程（{count} 个）"));
                    }
                    Err(error) => {
                        self.push_log("launcher", "error", error.clone());
                        self.notify_error(error);
                    }
                }
            }
            UiMessage::Log(result) => {
                self.log_busy = false;
                match result {
                    Ok(value) => match LogLookup::from_value(&value) {
                        Ok(lookup) => {
                            self.log_lookup = Some(lookup.clone());
                            self.modal = Modal::Log(lookup);
                        }
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => self.notify_error_from(&error),
                }
            }
            UiMessage::ConfigSet(result) | UiMessage::ConfigReset(result) => {
                self.config_mutating = false;
                match result {
                    Ok(_) => self.notify_ok("ww-manager 配置已更新"),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_config(cx);
                self.refresh_status(cx);
            }
            UiMessage::UpdateCheck(result) => {
                self.update_check_busy = false;
                let manual = std::mem::take(&mut self.manual_update_check);
                let mut feedback: Option<(bool, String)> = None;
                match result {
                    Ok(value) => match UpdateCheck::from_value(&value) {
                        Ok(check) => {
                            if let Some(status) = self.status.as_mut() {
                                if let Some(version) = &check.tool_version {
                                    status.tool_version = Some(version.clone());
                                }
                                if let Some(version) = &check.latest_tool_version {
                                    status.latest_tool_version = Some(version.clone());
                                }
                                status.update_available = check.tool_update_available;
                            }
                            if check.game_update_available {
                                if let Some(version) = &check.game_latest_version {
                                    self.push_log(
                                        "ww-manager",
                                        "info",
                                        format!("检测到游戏更新版本 {version}"),
                                    );
                                }
                            }
                            if manual {
                                feedback = Some(if check.game_update_available {
                                    (
                                        true,
                                        format!(
                                            "发现游戏新版本 {}",
                                            check
                                                .game_latest_version
                                                .as_deref()
                                                .unwrap_or("新版本")
                                        ),
                                    )
                                } else if check.tool_update_available {
                                    (
                                        true,
                                        format!(
                                            "ww-manager 可更新至 {}",
                                            check
                                                .latest_tool_version
                                                .as_deref()
                                                .unwrap_or("新版本")
                                        ),
                                    )
                                } else {
                                    (true, "已是最新版本".to_string())
                                });
                            }
                            self.update_check = Some(check);
                        }
                        Err(error) => {
                            self.push_log(
                                "ww-manager",
                                "warning",
                                format!("更新检查响应异常：{error}"),
                            );
                            if manual {
                                feedback = Some((false, format!("检查更新失败：{error}")));
                            }
                        }
                    },
                    Err(error) => {
                        self.push_log(
                            "ww-manager",
                            "warning",
                            format!("检查更新失败：{}", friendly_error(&error)),
                        );
                        if manual {
                            feedback =
                                Some((false, format!("检查更新失败：{}", friendly_error(&error))));
                        }
                    }
                }
                if let Some((ok, message)) = feedback {
                    if ok {
                        self.notify_ok(message);
                    } else {
                        self.notify_error(message);
                    }
                }
            }
            UiMessage::TierAction { tier, result } => {
                self.tier_busy = None;
                self.cancel_requested = false;
                match result {
                    Ok(_) => self.notify_ok(format!("{tier} 画质包操作完成")),
                    Err(error) => self.notify_error_from(&error),
                }
                self.clear_progress();
                self.refresh_resources(cx);
                self.refresh_status(cx);
            }
            UiMessage::Checkout(result) => {
                self.checkout_busy = false;
                self.checkout_target = None;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        self.clear_pending_if_action("checkout");
                        self.push_log("launcher", "success", "服务器切换操作完成");
                        self.notify_ok("服务器切换操作完成");
                    }
                    Err(error) => {
                        self.reload_pending_download();
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("服务器切换失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::GameJob { label, result } => {
                self.game_job = None;
                let kind = self.game_job_kind.take();
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        if kind == Some("sync") {
                            self.clear_pending_if_action("sync");
                        }
                        self.push_log("launcher", "success", format!("{label}完成"));
                        self.notify_ok(format!("{label}完成"));
                    }
                    Err(error) => {
                        if kind == Some("sync") {
                            self.reload_pending_download();
                        }
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("{label}失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_setup(cx);
                self.refresh_resources(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::Incremental { action, result } => {
                self.incremental_busy = None;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                let applied = action == "apply" || action == "update";
                let resumable = action == "download" || action == "update";
                match result {
                    Ok(_) => {
                        if resumable {
                            self.clear_pending_if_action("incremental-download");
                        }
                        if let Some(check) = self.update_check.as_mut() {
                            if applied {
                                check.game_update_available = false;
                                check.game_update_cached = false;
                            } else if action == "download" {
                                check.game_update_cached = true;
                            }
                        }
                        let release_kind = self
                            .update_check
                            .as_ref()
                            .map(|check| check.game_update_release_kind.as_str())
                            .unwrap_or_default();
                        let predownload = self.update_check.as_ref().is_some_and(|check| {
                            check.game_update_predownload
                                && check.game_update_release_kind != "patch"
                        });
                        let message = if action == "update" {
                            "游戏更新完成".to_string()
                        } else if applied {
                            "更新已应用".to_string()
                        } else if release_kind == "patch" {
                            "版本补丁下载完成".to_string()
                        } else if predownload {
                            "更新预下载完成".to_string()
                        } else {
                            "更新下载完成".to_string()
                        };
                        self.push_log("ww-manager", "success", message.clone());
                        self.notify_ok(message);
                    }
                    Err(error) => {
                        let download_complete =
                            self.pending_download.as_ref().is_some_and(|pending| {
                                pending.progress.total_bytes > 0
                                    && pending.progress.completed_bytes
                                        >= pending.progress.total_bytes
                            });
                        if action == "update" && download_complete {
                            self.clear_pending_if_action("incremental-download");
                        } else if resumable {
                            self.reload_pending_download();
                        }
                        let label = if applied {
                            "应用更新失败"
                        } else {
                            "下载更新失败"
                        };
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("{label}：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_resources(cx);
                self.check_updates(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::ResumeDownload(result) => {
                self.resume_busy = false;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        self.clear_pending_download();
                        self.push_log("launcher", "success", "上次未完成的下载已完成");
                        self.notify_ok("上次未完成的下载已完成");
                    }
                    Err(error) => {
                        self.reload_pending_download();
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("继续下载失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_resources(cx);
                self.check_updates(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::ToolUpdateLog { level, message } => {
                self.push_log("ww-manager", level, message);
                cx.notify();
            }
            UiMessage::ToolUpdate(result) => {
                self.tool_updating = false;
                match result {
                    Ok(value) => {
                        let success = value
                            .get("success")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        if success {
                            self.notify_ok("ww-manager 更新完成，正在重连后端");
                            self.reconnect_backend(cx);
                        } else {
                            let method = value
                                .get("method")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            let reason = value
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or("请查看运行日志");
                            self.notify_error(format!(
                                "ww-manager 更新未完成（{method}）：{reason}"
                            ));
                        }
                    }
                    Err(error) => self.notify_error_from(&error),
                }
                cx.notify();
            }
            UiMessage::WallpaperProgress(progress) => {
                self.wallpaper_progress = Some(progress);
            }
            UiMessage::WallpaperLog { level, message } => {
                self.push_log("wallpaper", level, message);
            }
            UiMessage::WallpaperFetch(result) => {
                self.wallpaper_busy = false;
                self.wallpaper_progress = None;
                self.cancel_requested = false;
                match result {
                    Ok(status) => {
                        self.wallpaper_pack = status;
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        self.notify_ok(format!(
                            "壁纸包已就绪（{}/{}）",
                            self.wallpaper_pack.installed_count, self.wallpaper_pack.total_count
                        ));
                    }
                    Err(error) => {
                        self.wallpaper_pack = wallpaper::status();
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        if error == "已取消" {
                            self.notify_ok("已取消拉取官方壁纸包");
                        } else {
                            self.notify_error(format!("拉取壁纸失败：{error}"));
                        }
                    }
                }
            }
            UiMessage::WallpaperRemoved(result) => {
                self.wallpaper_busy = false;
                self.wallpaper_progress = None;
                self.cancel_requested = false;
                match result {
                    Ok(status) => {
                        self.wallpaper_pack = status;
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        self.notify_ok("已删除已下载的壁纸包");
                    }
                    Err(error) => self.notify_error(format!("删除壁纸失败：{error}")),
                }
            }
            UiMessage::WallpaperPicked { kind, result } => {
                self.wallpaper_pick_busy = false;
                match result {
                    Ok(Some(path)) => {
                        let raw = path.to_string_lossy().into_owned();
                        if let Err(error) = self.apply_custom_wallpaper(&kind, &raw, cx) {
                            self.notify_error(error);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.notify_error(format!(
                            "无法打开系统文件选择器：{error}，可改用「手动输入路径」"
                        ));
                    }
                }
            }
            UiMessage::OnboardingBackendLog { level, message } => {
                self.onboarding.note = message.clone();
                self.push_log("backend-install", level, message);
                cx.notify();
            }
            UiMessage::OnboardingBackendDone(result) => {
                self.backend_install_running = false;
                self.backend_install_cancel.store(false, Ordering::SeqCst);
                match result {
                    Ok(version) => {
                        self.onboarding.error = None;
                        self.onboarding.note = format!("ww-manager 已安装：{version}");
                        self.reconnect_backend(cx);
                    }
                    Err(error) if error == "已取消" => {
                        self.onboarding.error = None;
                        self.onboarding.note = "已取消安装 ww-manager".into();
                    }
                    Err(error) => {
                        self.onboarding.note = "安装 ww-manager 失败".into();
                        self.onboarding.error = Some(error.clone());
                        self.notify_error(error);
                    }
                }
                cx.notify();
            }
            UiMessage::OnboardingDirPicked(result) => {
                self.onboarding_pick_busy = false;
                match result {
                    Ok(Some(path)) => {
                        self.onboarding.picked_dir = Some(path.to_string_lossy().into_owned());
                        self.onboarding.use_picked = true;
                        self.onboarding.error = None;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.onboarding.error =
                            Some(format!("无法打开目录选择器：{error}，可改用手动输入路径"));
                    }
                }
                cx.notify();
            }
            UiMessage::LauncherUpdate(result) => {
                self.launcher_update_busy = false;
                self.launcher_update = Some(match result {
                    Ok(tag) => {
                        if crate::release::is_newer_version(&tag, env!("CARGO_PKG_VERSION")) {
                            LauncherUpdateInfo::Available(tag)
                        } else {
                            LauncherUpdateInfo::UpToDate(tag)
                        }
                    }
                    Err(error) => LauncherUpdateInfo::Failed(error),
                });
                cx.notify();
            }
        }
    }

    pub fn apply_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::Ready { .. } => {}
            BackendEvent::Log { level, message, .. } => {
                self.push_log("ww-manager", &level, message);
            }
            BackendEvent::Progress {
                task_id,
                kind,
                label,
                completed,
                total,
                speed,
                state,
                file,
                action,
                downloading,
                ..
            } => {
                let detail = !matches!(
                    kind.as_deref(),
                    Some("download_overall" | "stage_overall" | "overall" | "stage_group")
                );
                if detail && state == "added" {
                    self.push_log("download", "info", format!("开始下载：{label}"));
                } else if detail && state == "removed" {
                    self.push_log("download", "info", format!("下载结束：{label}"));
                }
                if state == "removed" {
                    self.progress_tasks.remove(&task_id);
                } else {
                    self.progress_seq += 1;
                    let view = ProgressView {
                        kind,
                        label,
                        completed,
                        total,
                        speed,
                        seq: self.progress_seq,
                        file,
                        action,
                        downloading,
                    };
                    if view.is_overall() {
                        self.progress_seen_overall = true;
                    }
                    self.progress_tasks.insert(task_id, view);
                }
                self.progress = self.pick_progress();
                if let Some(progress) = self.progress.clone() {
                    self.update_checkpoint_from_progress(&progress);
                }
            }
            BackendEvent::Disconnected { message } => {
                self.backend_error = Some(message.clone());
                self.backend = None;
                self.status_busy = false;
                self.config_busy = false;
                self.resources_busy = false;
                self.setup_busy = false;
                self.clean_busy = false;
                self.checkout_busy = false;
                self.checkout_target = None;
                self.game_job = None;
                self.game_job_kind = None;
                self.incremental_busy = None;
                self.resume_busy = false;
                self.tool_updating = false;
                self.update_check = None;
                self.update_check_busy = false;
                self.manual_update_check = false;
                self.last_update_check = None;
                self.tier_busy = None;
                self.status = None;
                self.clear_progress();
                self.cancel_requested = false;
                self.push_log(
                    "ww-manager",
                    "error",
                    format!("与 ww-manager 的连接已断开：{message}"),
                );
                self.notify_error(format!("与 ww-manager 的连接已断开：{message}"));
            }
            BackendEvent::ProtocolError { message, .. } => {
                self.push_log("ww-manager", "warning", format!("协议警告：{message}"));
            }
        }
    }
}

fn describe_icons_outcome(outcome: &crate::ui_assets::IconSyncOutcome) -> String {
    if let Some(error) = &outcome.manifest_error {
        return format!("校验失败：{error}");
    }
    let mut parts = Vec::new();
    if !outcome.ready.is_empty() {
        parts.push(format!("新增 {}", outcome.ready.len()));
    }
    if outcome.skipped > 0 {
        parts.push(format!("已是最新 {}", outcome.skipped));
    }
    if !outcome.failed.is_empty() {
        parts.push(format!("失败 {}", outcome.failed.len()));
    }
    if !outcome.missing.is_empty() {
        parts.push(format!("缺失 {}", outcome.missing.len()));
    }
    if parts.is_empty() {
        "图标缓存已是最新".into()
    } else {
        parts.join(" · ")
    }
}
