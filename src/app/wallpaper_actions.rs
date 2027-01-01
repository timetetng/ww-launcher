use super::*;

impl LauncherView {
    pub fn start_wallpaper_picker(&mut self, kind: &str, cx: &mut Context<Self>) {
        if self.wallpaper_pick_busy || self.wallpaper_busy {
            return;
        }
        self.wallpaper_pick_busy = true;
        let tx = self.ui_tx.clone();
        let kind = kind.to_string();
        let kind_for_thread = kind.clone();
        thread::spawn(move || {
            let result = wallpaper::pick_dialog(&kind_for_thread);
            let _ = tx.send(UiMessage::WallpaperPicked { kind, result });
        });
        cx.notify();
    }

    pub fn open_wallpaper_manager(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::Wallpaper;
        cx.notify();
    }

    pub fn open_font_picker(
        &mut self,
        target: FontTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.system_fonts.is_empty() {
            self.system_fonts = crate::model::load_system_fonts();
        }
        self.font_search.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::FontPicker(target), cx);
    }

    pub fn select_font(&mut self, target: FontTarget, family: String, cx: &mut Context<Self>) {
        match target {
            FontTarget::Ui => self.settings.ui_font = family,
            FontTarget::Data => self.settings.data_font = family,
        }
        sync_fonts(&self.settings);
        match self.settings.save() {
            Ok(()) => self.notify_ok("字体已更新"),
            Err(error) => self.notify_error(error),
        }
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn open_theme_color_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.settings.theme_color.clone();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditThemeColor, cx);
    }

    pub fn save_theme_color(&mut self, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        let Some(rgb) = parse_hex_color(&raw) else {
            self.notify_error("请输入有效的十六进制颜色，例如 #7FE0E6");
            cx.notify();
            return;
        };
        self.apply_theme_color(rgb, cx);
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn apply_theme_color(&mut self, rgb: [u8; 3], cx: &mut Context<Self>) {
        let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        self.settings.theme_mode = "custom".into();
        self.settings.theme_color = hex;
        if let Err(error) = self.settings.save() {
            self.notify_error(error);
        } else {
            self.notify_ok("主题色已更新");
        }
        cx.notify();
    }

    pub fn open_backend_manager(&mut self, cx: &mut Context<Self>) {
        self.open_modal(Modal::Backend, cx);
        if self.backend.is_some() && self.update_check.is_none() && !self.update_check_busy {
            self.check_updates(cx);
        }
    }

    pub fn open_github(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg("https://github.com/timetetng/wutheringwaves-cli-manager")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开 ww-manager 的 GitHub 项目：{error}"));
        }
        cx.notify();
    }

    pub fn start_tool_update(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        if self.tool_updating {
            return;
        }
        self.tool_updating = true;
        let tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let config = managed::UpdateConfig::from_settings(
            &self.settings.update_channel,
            &self.settings.update_github_mirror,
            &self.settings.update_pypi_mirror,
        );
        let managed_backend = managed::is_managed(Path::new(&BackendConfig::default().program));
        thread::spawn(move || {
            let result = if managed_backend {
                let cancel = AtomicBool::new(false);
                let mut log = |level: &'static str, message: String| {
                    let _ = log_tx.send(UiMessage::ToolUpdateLog { level, message });
                };
                managed::update(&cancel, &config, &mut log)
                    .map(|version| {
                        serde_json::json!({
                            "success": true,
                            "method": "managed",
                            "version": version
                        })
                    })
                    .map_err(BackendError::Io)
            } else {
                client.update()
            };
            let _ = tx.send(UiMessage::ToolUpdate(result));
        });
        cx.notify();
    }

    pub fn open_update_mirror_editor(
        &mut self,
        field: UpdateMirrorField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = match field {
            UpdateMirrorField::Github => self.settings.update_github_mirror.clone(),
            UpdateMirrorField::Pypi => self.settings.update_pypi_mirror.clone(),
        };
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditUpdateMirror(field), cx);
    }

    pub fn save_update_mirror(&mut self, field: UpdateMirrorField, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        let normalized = match crate::model::normalize_mirror_url_input(&raw) {
            Ok(value) => value,
            Err(error) => {
                self.notify_error(error);
                cx.notify();
                return;
            }
        };
        match field {
            UpdateMirrorField::Github => self.settings.update_github_mirror = normalized,
            UpdateMirrorField::Pypi => self.settings.update_pypi_mirror = normalized,
        }
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok(match field {
                    UpdateMirrorField::Github => "已保存自定义 GitHub 代理前缀",
                    UpdateMirrorField::Pypi => "已保存自定义 PyPI 索引",
                });
                self.modal = Modal::None;
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn open_wallpaper_path_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .settings
            .custom_wallpaper_path
            .clone()
            .unwrap_or_default();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.modal = Modal::WallpaperPath;
        cx.notify();
    }

    pub fn save_wallpaper_path(&mut self, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.notify_error("请输入本地图片或目录路径");
            cx.notify();
            return;
        }
        match self.apply_custom_wallpaper_path(&raw, cx) {
            Ok(()) => {
                self.modal = Modal::Wallpaper;
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn set_wallpaper_source(&mut self, source: &str, cx: &mut Context<Self>) {
        let images = if source == "custom" {
            let images = wallpaper::collect_custom_images(
                self.settings.custom_wallpaper_kind.as_deref(),
                self.settings.custom_wallpaper_path.as_deref(),
            );
            if images.is_empty() {
                self.notify_error("还没有选择自定义背景的目录或图片");
                cx.notify();
                return;
            }
            images
        } else {
            Vec::new()
        };
        let mut next = self.settings.clone();
        next.wallpaper_source = source.to_string();
        next.wallpaper = None;
        if let Err(error) = next.save() {
            self.notify_error(error);
            cx.notify();
            return;
        }
        self.settings = next;
        if source == "custom" {
            self.custom_images = images;
        }
        self.rebuild_wallpaper_pool(None);
        cx.notify();
    }

    pub fn clear_custom_wallpaper(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        crate::ops::clear_custom_wallpaper(&mut next);
        if let Err(error) = next.save() {
            self.notify_error(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.custom_images.clear();
        self.rebuild_wallpaper_pool(None);
        self.notify_ok("已清除自定义背景");
        cx.notify();
    }

    pub fn start_wallpaper_fetch(&mut self, cx: &mut Context<Self>) {
        if self.wallpaper_busy {
            return;
        }
        self.wallpaper_busy = true;
        self.wallpaper_progress = None;
        self.wallpaper_cancel.store(false, Ordering::SeqCst);
        let tx = self.ui_tx.clone();
        let progress_tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let cancel = self.wallpaper_cancel.clone();
        thread::spawn(move || {
            let result = wallpaper::fetch_pack(
                cancel.as_ref(),
                |progress| {
                    let _ = progress_tx.send(UiMessage::WallpaperProgress(progress));
                },
                |level, message| {
                    let _ = log_tx.send(UiMessage::WallpaperLog { level, message });
                },
            );
            let _ = tx.send(UiMessage::WallpaperFetch(result));
        });
        cx.notify();
    }

    pub fn remove_wallpaper_pack(&mut self, cx: &mut Context<Self>) {
        if self.wallpaper_busy {
            return;
        }
        self.wallpaper_busy = true;
        self.wallpaper_progress = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = wallpaper::remove_pack();
            let _ = tx.send(UiMessage::WallpaperRemoved(result));
        });
        cx.notify();
    }
}
