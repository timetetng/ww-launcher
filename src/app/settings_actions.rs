use super::*;

impl LauncherView {
    pub fn open_game_dir(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.effective_path() else {
            self.notify_error("尚未设置游戏目录");
            cx.notify();
            return;
        };
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(&path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开游戏目录：{error}"));
        }
        cx.notify();
    }

    pub fn open_config_dir(&mut self, cx: &mut Context<Self>) {
        let path = crate::model::settings_path();
        let Some(parent) = path.parent() else {
            self.notify_error("配置路径无效");
            cx.notify();
            return;
        };
        if let Err(error) = std::fs::create_dir_all(parent) {
            self.notify_error(format!("无法创建配置目录：{error}"));
            cx.notify();
            return;
        }
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(parent)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开配置目录：{error}"));
        }
        cx.notify();
    }

    pub fn refresh_icons_summary(&mut self, cx: &mut Context<Self>) {
        self.icons_summary = Some(crate::ui_assets::icon_cache_summary());
        cx.notify();
    }

    pub fn start_icons_sync(&mut self, cx: &mut Context<Self>) {
        if self.icons_full_busy || self.stats_icons_busy {
            return;
        }
        self.icons_full_busy = true;
        self.icons_result = None;
        self.icons_progress = Some(crate::ui_assets::IconProgress::default());
        self.push_log("assets", "info", "开始校验并补齐图标缓存");
        let _ = crate::ui_assets::ensure_all_icons_for_ui(self.ui_tx.clone());
        cx.notify();
    }

    pub fn reset_app_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let game_dir = self.settings.game_dir.clone();
        self.settings = AppSettings::default();
        self.settings.game_dir = game_dir;
        let defaults = [
            (
                self.slider_brightness.clone(),
                self.settings.background_brightness as f32,
            ),
            (
                self.slider_blur.clone(),
                self.settings.background_blur as f32,
            ),
            (
                self.slider_glass.clone(),
                self.settings.glass_opacity as f32,
            ),
            (
                self.slider_speed.clone(),
                self.settings.tab_animation_speed as f32,
            ),
        ];
        for (state, value) in defaults {
            state.update(cx, |state, cx| {
                state.set_value(SliderValue::Single(value), window, cx);
            });
        }
        self.custom_images.clear();
        self.palette_cache.clear();
        self.idle_secs = 0;
        self.paused = false;
        sync_fonts(&self.settings);
        match self.settings.save() {
            Ok(()) => self.notify_ok("已恢复默认应用设置"),
            Err(error) => self.notify_error(error),
        }
        self.rebuild_wallpaper_pool(None);
        self.refresh_setup(cx);
        cx.notify();
    }

    pub fn open_config_editor(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = &self.config else {
            return;
        };
        let Some(item) = config.items.iter().find(|item| item.key == key) else {
            return;
        };
        let value = crate::model::edit_value(&item.value);
        let description = item.description.clone();
        let key = key.to_string();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditConfig { key, description }, cx);
    }

    pub fn open_game_dir_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .effective_path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditGameDir, cx);
    }

    pub fn open_meta_editor(
        &mut self,
        field: MetaField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = field.value(&self.settings);
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditMeta(field), cx);
    }

    pub fn save_meta_edit(
        &mut self,
        field: MetaField,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        if field == MetaField::EnvVars
            && let Err(error) = runtime::parse_env_vars(&raw)
        {
            self.notify_error(error);
            cx.notify();
            return;
        }
        if field == MetaField::Resolution
            && let Err(error) = runtime::parse_resolution(&raw)
        {
            self.notify_error(error);
            cx.notify();
            return;
        }
        match field {
            MetaField::LaunchCommand => self.settings.launch_command = raw,
            MetaField::ProtonVersion => {
                self.settings.proton_version = if raw.is_empty() { "latest".into() } else { raw };
            }
            MetaField::ProtonDir => self.settings.proton_dir = raw,
            MetaField::PrefixPath => self.settings.prefix_path = raw,
            MetaField::EnvVars => self.settings.env_vars = raw,
            MetaField::Resolution => self.settings.resolution = raw,
            MetaField::ExtraArgs => self.settings.extra_args = raw,
        }
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok(format!("已保存{}", field.title()));
                self.modal = Modal::None;
                self.refresh_setup(cx);
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn set_setting(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut AppSettings)) {
        update(&mut self.settings);
        match self.settings.save() {
            Ok(()) => self.refresh_setup(cx),
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn save_game_dir(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let value = self.text_input.read(cx).value().trim().to_string();
        self.settings.game_dir = value;
        self.settings_dirty = false;
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok("已保存游戏目录");
                self.modal = Modal::None;
                self.resources = None;
                self.clean_categories = None;
                self.selected_clean.clear();
                self.refresh_status(cx);
                self.refresh_setup(cx);
                if self.effective_path().is_some() {
                    self.refresh_resources(cx);
                }
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn save_config_edit(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let raw = self.text_input.read(cx).value().trim().to_string();
        let value = serde_json::from_str::<Value>(&raw).unwrap_or(Value::String(raw));
        if self.config_mutating {
            return;
        }
        self.config_mutating = true;
        self.modal = Modal::None;
        let tx = self.ui_tx.clone();
        let key = key.to_string();
        thread::spawn(move || {
            let result = client.config_set(&key, value);
            let _ = tx.send(UiMessage::ConfigSet(result));
        });
        cx.notify();
    }

    pub fn reset_config_key(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.config_mutating {
            return;
        }
        self.config_mutating = true;
        let tx = self.ui_tx.clone();
        let key = key.to_string();
        thread::spawn(move || {
            let result = client.config_unset(&key);
            let _ = tx.send(UiMessage::ConfigReset(result));
        });
        cx.notify();
    }

    pub fn ask_download_game(&mut self, cx: &mut Context<Self>) {
        let server = self
            .servers
            .get(self.download_server)
            .map(|server| server.key.to_string())
            .unwrap_or_else(|| "cn".into());
        let server_name = self
            .servers
            .get(self.download_server)
            .map(|server| server.name)
            .unwrap_or("官服");
        let tier = TIER_LABELS
            .get(self.download_tier)
            .map(|(key, _)| (*key).to_string())
            .unwrap_or_else(|| "HD".into());
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "下载并安装游戏".into(),
                message: format!(
                    "将通过 ww-manager 下载 {server_name} 的 {tier} 游戏本体与资源包，可能需要数十 GB 磁盘空间和较长时间。已有文件会按清单补齐或校验。"
                ),
                confirm_label: "开始下载".into(),
                danger: false,
                action: ConfirmAction::DownloadGame { server, tier },
            }),
            cx,
        );
    }

    pub fn start_sync(&mut self, new_version: bool, recheck: bool, cx: &mut Context<Self>) {
        let label = if new_version {
            "正在校验新版本文件"
        } else if recheck {
            "正在重新哈希校验全部文件"
        } else {
            "正在校验并修复游戏文件"
        };
        self.start_game_job(
            label.to_string(),
            "sync",
            move |client, path| client.sync(&path, false, new_version, recheck),
            cx,
        );
    }

    pub(super) fn start_game_job(
        &mut self,
        label: String,
        kind: &'static str,
        job: impl FnOnce(BackendClient, PathBuf) -> Result<Value, BackendError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.game_job.is_some() {
            return;
        }
        self.game_job = Some(label.clone());
        self.game_job_kind = Some(kind);
        self.last_checkpoint_save = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = job(client, path);
            let _ = tx.send(UiMessage::GameJob { label, result });
        });
        cx.notify();
    }
}
