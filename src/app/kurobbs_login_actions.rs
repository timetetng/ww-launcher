use super::*;

const KUROBBS_LOGIN_TIMEOUT: Duration = Duration::from_secs(180);
const KUROBBS_HTTP_TIMEOUT: Duration = Duration::from_secs(20);

fn kurobbs_config_file() -> PathBuf {
    ww_launcher::kurobbs::config::config_path(&crate::model::settings_path())
}

pub(crate) fn open_kurobbs_login_url(url: &str) -> Result<(), String> {
    std::process::Command::new("xdg-open")
        .arg(url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

impl LauncherView {
    pub fn refresh_kurobbs_config(&mut self, cx: &mut Context<Self>) {
        match ww_launcher::kurobbs::config::load_config(&kurobbs_config_file()) {
            Ok(config) => {
                self.kurobbs_login.config = config;
                self.kurobbs_login.config_error = None;
            }
            Err(error) => {
                self.kurobbs_login.config = None;
                self.kurobbs_login.config_error = Some(error);
            }
        }
        cx.notify();
    }

    pub fn refresh_kurobbs_accounts(&mut self, cx: &mut Context<Self>) {
        if self.kurobbs_login.accounts_busy {
            return;
        }
        let Some(token) = self
            .kurobbs_login
            .config
            .as_ref()
            .filter(|config| config.has_token())
            .map(|config| config.token.clone())
        else {
            return;
        };
        self.kurobbs_login.accounts_busy = true;
        self.kurobbs_login.accounts_error = None;
        self.kurobbs_login.accounts_seq = self.kurobbs_login.accounts_seq.wrapping_add(1);
        let seq = self.kurobbs_login.accounts_seq;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = (|| {
                let transport =
                    ww_launcher::kurobbs::http::ReqwestTransport::new(KUROBBS_HTTP_TIMEOUT)
                        .map_err(|error| format!("无法初始化 HTTP 客户端：{error}"))?;
                let roles = ww_launcher::kurobbs::login::fetch_roles(&token, &transport)?;
                Ok((token, roles))
            })();
            let _ = tx.send(UiMessage::KurobbsAccounts { seq, result });
        });
        cx.notify();
    }

    pub(crate) fn apply_kurobbs_accounts(
        &mut self,
        token: &str,
        roles: Vec<ww_launcher::kurobbs::model::GameRole>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let current = self
            .kurobbs_login
            .config
            .as_ref()
            .map(|config| config.token.as_str());
        if current != Some(token) {
            return Err("库街区登录状态已变化，请刷新账号列表".into());
        }
        let config =
            ww_launcher::kurobbs::login::apply_accounts(&kurobbs_config_file(), token, &roles)?;
        self.kurobbs_login.config = Some(config);
        self.kurobbs_login.config_error = None;
        self.kurobbs_login.accounts = roles;
        self.kurobbs_login.accounts_error = None;
        self.refresh_stats(cx);
        Ok(())
    }

    fn abort_kurobbs_web_login(&mut self) {
        self.kurobbs_login.web_cancel.store(true, Ordering::SeqCst);
        self.kurobbs_login.web_busy = false;
        self.kurobbs_login.web_url = None;
        self.kurobbs_login.web_seq = self.kurobbs_login.web_seq.wrapping_add(1);
    }

    pub(crate) fn apply_saved_kurobbs_token(
        &mut self,
        config: ww_launcher::kurobbs::config::KurobbsConfig,
        message: &str,
        cx: &mut Context<Self>,
    ) {
        self.kurobbs_login.config = Some(config);
        self.kurobbs_login.config_error = None;
        self.kurobbs_login.accounts.clear();
        self.kurobbs_login.accounts_error = None;
        self.kurobbs_login.accounts_busy = false;
        self.kurobbs_login.accounts_seq = self.kurobbs_login.accounts_seq.wrapping_add(1);
        self.notify_ok(message);
        self.refresh_kurobbs_accounts(cx);
        self.refresh_stats(cx);
    }

    pub fn save_kurobbs_token(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let token = self.kurobbs_token_input.read(cx).value().trim().to_string();
        if token.is_empty() {
            self.notify_error("请输入库街区 token");
            cx.notify();
            return;
        }
        if self.kurobbs_login.token_save_busy {
            return;
        }
        if self.kurobbs_login.web_busy {
            self.abort_kurobbs_web_login();
        }
        self.kurobbs_login.token_save_busy = true;
        self.kurobbs_token_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = (|| {
                let transport =
                    ww_launcher::kurobbs::http::ReqwestTransport::new(KUROBBS_HTTP_TIMEOUT)
                        .map_err(|error| format!("无法初始化 HTTP 客户端：{error}"))?;
                ww_launcher::kurobbs::login::fetch_roles(&token, &transport).map(|_| ())
            })();
            let _ = tx.send(UiMessage::KurobbsTokenValidated { token, result });
        });
        cx.notify();
    }

    pub fn start_kurobbs_login(&mut self, cx: &mut Context<Self>) {
        if self.kurobbs_login.web_busy {
            return;
        }
        self.kurobbs_login.web_seq = self.kurobbs_login.web_seq.wrapping_add(1);
        let seq = self.kurobbs_login.web_seq;
        self.kurobbs_login.web_busy = true;
        self.kurobbs_login.web_url = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.kurobbs_login.web_cancel = cancel.clone();
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let transport =
                match ww_launcher::kurobbs::http::ReqwestTransport::new(KUROBBS_HTTP_TIMEOUT) {
                    Ok(transport) => transport,
                    Err(error) => {
                        let _ = tx.send(UiMessage::KurobbsLoginDone {
                            seq,
                            result: Err(format!("无法初始化 HTTP 客户端：{error}")),
                        });
                        return;
                    }
                };
            let ready_tx = tx.clone();
            let mut on_ready = |url: &str| {
                let _ = ready_tx.send(UiMessage::KurobbsLoginReady {
                    seq,
                    url: url.to_string(),
                });
            };
            let result = ww_launcher::kurobbs::login::run_login_server_with_cancel(
                &transport,
                KUROBBS_LOGIN_TIMEOUT,
                &cancel,
                &mut on_ready,
            );
            let _ = tx.send(UiMessage::KurobbsLoginDone { seq, result });
        });
        cx.notify();
    }

    pub fn cancel_kurobbs_login(&mut self, cx: &mut Context<Self>) {
        if !self.kurobbs_login.web_busy {
            return;
        }
        self.abort_kurobbs_web_login();
        self.notify_ok("已取消库街区登录");
        cx.notify();
    }

    pub fn switch_kurobbs_account(
        &mut self,
        role: ww_launcher::kurobbs::model::GameRole,
        cx: &mut Context<Self>,
    ) {
        match ww_launcher::kurobbs::login::switch_account(&kurobbs_config_file(), &role) {
            Ok(config) => {
                self.kurobbs_login.config = Some(config);
                self.kurobbs_login.config_error = None;
                self.notify_ok("已切换库街区账号");
                self.refresh_stats(cx);
            }
            Err(error) => self.notify_error(format!("切换账号失败：{error}")),
        }
        cx.notify();
    }

    pub fn open_kurobbs_account_menu(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::KurobbsAccountMenu;
        cx.notify();
    }

    pub fn open_kurobbs_logout_confirm(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::Confirm(ConfirmDialog {
            title: "退出库街区登录".into(),
            message: "退出后将清除本机保存的 token 与账号会话，需要重新登录才能同步战绩数据。"
                .into(),
            confirm_label: "退出登录".into(),
            danger: true,
            action: ConfirmAction::KurobbsLogout,
        });
        cx.notify();
    }

    pub fn logout_kurobbs(&mut self, cx: &mut Context<Self>) {
        if self.kurobbs_login.web_busy {
            self.abort_kurobbs_web_login();
        }
        match ww_launcher::kurobbs::login::logout(&kurobbs_config_file()) {
            Ok(config) => {
                self.kurobbs_login.config = Some(config);
                self.kurobbs_login.config_error = None;
                self.kurobbs_login.accounts.clear();
                self.kurobbs_login.accounts_error = None;
                self.kurobbs_login.accounts_busy = false;
                self.kurobbs_login.accounts_seq = self.kurobbs_login.accounts_seq.wrapping_add(1);
                self.notify_ok("已退出库街区");
                self.refresh_stats(cx);
            }
            Err(error) => self.notify_error(format!("退出库街区失败：{error}")),
        }
        cx.notify();
    }
}
