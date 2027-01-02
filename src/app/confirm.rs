use super::*;

impl LauncherView {
    pub fn confirm_action(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        match action {
            ConfirmAction::SetupRun => self.start_setup(cx),
            ConfirmAction::CleanTargets(targets) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.effective_path() else {
                    self.notify_error("请先在设置或安装引导中选择游戏目录");
                    cx.notify();
                    return;
                };
                if self.clean_busy {
                    return;
                }
                self.clean_busy = true;
                self.modal = Modal::None;
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = crate::ops::delete_clean_targets(&client, &path, &targets);
                    let _ = tx.send(UiMessage::CleanDone(result));
                });
                cx.notify();
            }
            ConfirmAction::RemoveTier(tier) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.path_required() else {
                    cx.notify();
                    return;
                };
                if self.tier_busy.is_some() {
                    return;
                }
                self.modal = Modal::None;
                self.tier_busy = Some(tier.clone());
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.resource_remove(&path, &tier, true);
                    let _ = tx.send(UiMessage::TierAction { tier, result });
                });
                cx.notify();
            }
            ConfirmAction::InstallTier(tier) => {
                self.modal = Modal::None;
                self.install_tier(&tier, cx);
            }
            ConfirmAction::Checkout(server) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.path_required() else {
                    cx.notify();
                    return;
                };
                if self.checkout_busy {
                    return;
                }
                if self.confirm_remember && !self.settings.skip_server_switch_confirm {
                    self.settings.skip_server_switch_confirm = true;
                    if let Err(error) = self.settings.save() {
                        self.notify_error(error);
                    }
                }
                self.modal = Modal::None;
                self.checkout_busy = true;
                self.checkout_target = Some(server.clone());
                self.last_checkpoint_save = None;
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.checkout(&path, &server, false, false, None);
                    let _ = tx.send(UiMessage::Checkout(result));
                });
                cx.notify();
            }
            ConfirmAction::DownloadGame { server, tier } => {
                self.modal = Modal::None;
                self.start_game_job(
                    format!("正在下载 {server} · {tier} 游戏文件"),
                    "download",
                    move |client, path| client.download(&path, &server, &tier, false),
                    cx,
                );
            }
            ConfirmAction::KurobbsLogout => {
                self.modal = Modal::None;
                self.logout_kurobbs(cx);
            }
            ConfirmAction::StopGame => {
                let Some(path) = self.path_required() else {
                    self.modal = Modal::None;
                    cx.notify();
                    return;
                };
                if self.stopping_game {
                    return;
                }
                self.modal = Modal::None;
                self.stopping_game = true;
                let settings = self.settings.clone();
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = runtime::stop_game(&path, &settings);
                    let _ = tx.send(UiMessage::GameStop(result));
                });
                cx.notify();
            }
        }
    }
}
