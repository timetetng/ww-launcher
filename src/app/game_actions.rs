use super::background::spawn_config;
use super::*;

impl LauncherView {
    pub fn refresh_config(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.config_busy {
            return;
        }
        self.config_busy = true;
        spawn_config(client, self.ui_tx.clone());
        cx.notify();
    }

    pub fn refresh_resources(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.effective_path() else {
            self.resources = None;
            return;
        };
        if self.resources_busy {
            return;
        }
        self.resources_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.resource_list(&path);
            let _ = tx.send(UiMessage::Resources(result));
        });
        cx.notify();
    }

    pub fn refresh_setup(&mut self, cx: &mut Context<Self>) {
        let path = self.effective_path();
        self.setup = Some(runtime::status(&self.settings, path.as_deref()));
        self.setup_busy = false;
        cx.notify();
    }

    pub fn refresh_clean(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.path_required() else {
            self.clean_categories = None;
            cx.notify();
            return;
        };
        if self.clean_busy {
            return;
        }
        self.clean_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.clean_list(&path);
            let _ = tx.send(UiMessage::Clean(result));
        });
        cx.notify();
    }

    pub fn request_log(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.log_busy {
            return;
        }
        self.log_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.log(&path);
            let _ = tx.send(UiMessage::Log(result));
        });
        cx.notify();
    }

    pub fn select_server(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.servers.len() {
            return;
        }
        self.selected_server = index;
        self.idle_secs = 0;
        if let Some(status) = &self.status {
            let active = status.server.as_deref();
            let target = self.servers[index].key;
            if active != Some(target) {
                if self.settings.skip_server_switch_confirm {
                    self.confirm_action(ConfirmAction::Checkout(target.to_string()), cx);
                } else {
                    self.confirm_remember = false;
                    self.open_modal(
                        Modal::Confirm(ConfirmDialog {
                            title: "切换服务器".into(),
                            message: format!(
                                "将尝试把游戏切换到{}。可能需要下载差分资源，请确认已了解 ww-manager 的提示。",
                                self.servers[index].name
                            ),
                            confirm_label: "开始切换".into(),
                            danger: true,
                            action: ConfirmAction::Checkout(target.to_string()),
                        }),
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    pub fn ask_stop_game(&mut self, cx: &mut Context<Self>) {
        if !self.game_running || self.stopping_game {
            return;
        }
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "关闭游戏".into(),
                message: "将关闭鸣潮及其后台辅助进程（SDK、平台组件和运行环境服务）。未保存的游戏进度可能丢失。".into(),
                confirm_label: "关闭游戏".into(),
                danger: true,
                action: ConfirmAction::StopGame,
            }),
            cx,
        );
    }

    pub fn launch_game(&mut self, cx: &mut Context<Self>) {
        if self.launching || self.stopping_game {
            return;
        }
        if self.game_running {
            self.ask_stop_game(cx);
            return;
        }
        if self.incremental_busy.as_deref() == Some("apply") {
            self.notify_ok("正在应用更新，请稍候");
            cx.notify();
            return;
        }
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        let settings = self.settings.clone();
        let tier = crate::ops::launch_tier(self.status.as_ref(), self.resources.as_deref());
        let game_version = self
            .status
            .as_ref()
            .and_then(|status| status.game_version.clone());
        self.launching = true;
        self.game_launch_started = Some(Instant::now());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = runtime::launch_with_version(
                &settings,
                &path,
                tier.as_deref(),
                game_version.as_deref(),
            );
            let _ = tx.send(UiMessage::Launch(result));
        });
        cx.notify();
    }

    pub fn start_setup(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.setup_running {
            return;
        }
        self.setup_running = true;
        if !matches!(self.modal, Modal::Onboarding) {
            self.modal = Modal::None;
        }
        self.setup_cancel.store(false, Ordering::SeqCst);
        self.last_log = Some(if cfg!(windows) {
            "准备检查 Windows 运行环境".into()
        } else {
            "准备安装 Linux 运行环境".into()
        });
        let tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let settings = self.settings.clone();
        let cancel = self.setup_cancel.clone();
        thread::spawn(move || {
            let mut log = |line: String| {
                let _ = log_tx.send(UiMessage::RuntimeLog(line));
            };
            let options = SetupOptions {
                yes: true,
                cancel: Some(cancel),
                ..SetupOptions::default()
            };
            let result = runtime::setup_runtime(&settings, &path, &options, &mut log);
            let _ = tx.send(UiMessage::SetupDone(result));
        });
        cx.notify();
    }

    pub fn cancel_setup(&mut self, cx: &mut Context<Self>) {
        if !self.setup_running || self.setup_cancel.swap(true, Ordering::SeqCst) {
            return;
        }
        self.push_log("runtime", "info", "正在取消运行环境检查…");
        cx.notify();
    }

    pub fn ask_install_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        let upper = tier.to_uppercase();
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: format!("安装 {upper} 画质包"),
                message: format!(
                    "将调用 ww-manager 下载并校验 {upper} 画质资源，可能需要数十 GB 磁盘空间和较长时间。安装过程中可查看底部实时进度。"
                ),
                confirm_label: "开始下载".into(),
                danger: false,
                action: ConfirmAction::InstallTier(upper),
            }),
            cx,
        );
    }

    pub fn install_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        if self.tier_busy.is_some() {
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
        let tier_owned = tier.to_string();
        let resources = self.resources.clone();
        self.tier_busy = Some(tier_owned.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = crate::ops::install_resource(
                &client,
                &path,
                &tier_owned,
                resources.as_deref(),
                false,
                None,
                None,
            );
            let _ = tx.send(UiMessage::TierAction {
                tier: tier_owned,
                result,
            });
        });
        cx.notify();
    }

    pub fn use_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        if self.tier_busy.is_some() {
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
        let tier_owned = tier.to_string();
        self.tier_busy = Some(tier_owned.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.resource_use(&path, &tier_owned);
            let _ = tx.send(UiMessage::TierAction {
                tier: tier_owned,
                result,
            });
        });
        cx.notify();
    }

    pub fn ask_remove_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        let upper = tier.to_uppercase();
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: format!("移除 {upper} 画质包"),
                message: "将删除该画质档位的已安装文件，之后可以重新安装。".into(),
                confirm_label: "移除".into(),
                danger: true,
                action: ConfirmAction::RemoveTier(upper),
            }),
            cx,
        );
    }

    pub fn ask_setup_run(&mut self, cx: &mut Context<Self>) {
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: if cfg!(windows) {
                    "检查 Windows 运行环境".into()
                } else {
                    "安装 Linux 运行环境".into()
                },
                message: if cfg!(windows) {
                    "将校验游戏目录与游戏主程序。Windows 直接运行原生程序，不会下载或安装其他运行环境。日志会显示在底部状态栏。".into()
                } else {
                    "将由启动器直接下载并校验 dwproton、初始化 prefix 并配置 DXVK/VKD3D/字体。需要 curl、tar、sha512sum 等系统工具；不会自动调用 sudo 或系统包管理器。日志会显示在底部状态栏。".into()
                },
                confirm_label: if cfg!(windows) {
                    "开始检查".into()
                } else {
                    "开始安装".into()
                },
                danger: true,
                action: ConfirmAction::SetupRun,
            }),
            cx,
        );
    }

    pub fn ask_clean_selected(&mut self, cx: &mut Context<Self>) {
        let Some(categories) = &self.clean_categories else {
            return;
        };
        let mut targets = Vec::new();
        let mut has_uninstall = false;
        let mut has_tier_cleanup = false;
        let mut has_server_cleanup = false;
        for category in categories {
            for target in &category.targets {
                if self.selected_clean.contains(&target.key)
                    && !target.empty
                    && target.blocked.is_none()
                {
                    if target.cleanup == "uninstall" {
                        has_uninstall = true;
                    }
                    if target.cleanup == "tier" {
                        has_tier_cleanup = true;
                    }
                    if target.cleanup == "delta" {
                        has_server_cleanup = true;
                    }
                    targets.push((target.key.clone(), target.server.clone()));
                }
            }
        }
        if targets.is_empty() {
            self.notify_error("请先选择可清理的项目");
            cx.notify();
            return;
        }
        let message = if has_uninstall {
            "警告：选中的项目包含「卸载游戏本体」，将删除游戏目录下除 .ww_manager 以外的全部游戏文件，无法从启动器恢复。请确认仍要继续。".to_string()
        } else if has_tier_cleanup {
            "选中的项目包含画质档位资源，将移除对应档位的已安装文件与缓存，之后需要重新下载安装。此操作不可从启动器恢复。".to_string()
        } else if has_server_cleanup {
            "将删除选中服务器对应的缓存与切换补丁，之后可能需要重新下载。此操作不可从启动器恢复。"
                .to_string()
        } else {
            "将永久删除选中的缓存和残留文件，无法从启动器恢复。".to_string()
        };
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: if has_uninstall {
                    "确认卸载游戏本体？".into()
                } else {
                    format!("清理 {} 个项目", targets.len())
                },
                message,
                confirm_label: if has_uninstall {
                    "确认卸载".into()
                } else {
                    "确认清理".into()
                },
                danger: true,
                action: ConfirmAction::CleanTargets(targets),
            }),
            cx,
        );
    }

    pub fn reconnect_backend(&mut self, cx: &mut Context<Self>) {
        self.backend = None;
        self.status = None;
        self.config = None;
        self.resources = None;
        self.clean_categories = None;
        self.update_check = None;
        self.update_check_busy = false;
        self.manual_update_check = false;
        self.last_update_check = None;
        self.selected_clean.clear();
        self.clear_progress();
        self.backend_error = None;
        match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => {
                self.backend = Some(client);
                self.notify_ok("ww-manager 已重新连接");
                self.refresh_status(cx);
                self.refresh_config(cx);
                self.refresh_setup(cx);
                self.check_updates(cx);
                match self.page {
                    Page::Install => {
                        self.refresh_resources(cx);
                    }
                    Page::Clean if self.effective_path().is_some() => self.refresh_clean(cx),
                    _ => {}
                }
            }
            Err(error) => {
                let message = format!("重新连接 ww-manager 失败：{error}");
                self.backend_error = Some(error.to_string());
                self.push_log("ww-manager", "error", message.clone());
                self.notify_error(message);
            }
        }
        cx.notify();
    }
}
