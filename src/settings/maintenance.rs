use super::*;

impl LauncherView {
    pub(crate) fn render_maintenance_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let config_file = settings_path().display().to_string();
        let github_mirror = if self.settings.update_github_mirror.trim().is_empty() {
            "未设置（使用内置镜像）".to_string()
        } else {
            self.settings.update_github_mirror.clone()
        };
        let pypi_mirror = if self.settings.update_pypi_mirror.trim().is_empty() {
            "未设置（使用内置镜像）".to_string()
        } else {
            self.settings.update_pypi_mirror.clone()
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(section_title(
                        t,
                        "更新渠道",
                        "启动器安装和更新托管 ww-manager 后端时使用的下载源",
                    ))
                    .child(setting_row(
                        t,
                        "渠道",
                        "自动：官方源优先，失败后回退镜像；仅官方：不使用镜像；仅镜像：只使用镜像源",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .child(segmented_option(
                                "update-channel-auto",
                                "自动",
                                self.settings.update_channel == "auto",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "auto".into();
                                    });
                                }),
                            ))
                            .child(segmented_option(
                                "update-channel-official",
                                "仅官方",
                                self.settings.update_channel == "official",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "official".into();
                                    });
                                }),
                            ))
                            .child(segmented_option(
                                "update-channel-mirror",
                                "仅镜像",
                                self.settings.update_channel == "mirror",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "mirror".into();
                                    });
                                }),
                            )),
                    ))
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("自定义 GitHub 代理前缀"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("用于 uv 发布包和 Python 解释器"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(11.))
                                            .text_color(t.text_secondary)
                                            .child(github_mirror),
                                    ),
                            )
                            .child(small_button(
                                "edit-update-github-mirror",
                                "编辑",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_update_mirror_editor(
                                        crate::app::UpdateMirrorField::Github,
                                        window,
                                        cx,
                                    );
                                }),
                            )),
                    )
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("自定义 PyPI 索引"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("用于安装和更新 ww-manager 及其依赖"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(11.))
                                            .text_color(t.text_secondary)
                                            .child(pypi_mirror),
                                    ),
                            )
                            .child(small_button(
                                "edit-update-pypi-mirror",
                                "编辑",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_update_mirror_editor(
                                        crate::app::UpdateMirrorField::Pypi,
                                        window,
                                        cx,
                                    );
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(17.))
                            .text_color(t.text_faint)
                            .child("修改后立即写入应用设置。自定义项留空时使用内置镜像；环境变量 WW_LAUNCHER_UPDATE_CHANNEL、WW_LAUNCHER_GITHUB_MIRROR、WW_LAUNCHER_PYPI_MIRROR 可临时覆盖设置。"),
                    ),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(t, "本地存储", "配置与日志位置"))
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(10.5))
                            .line_height(px(16.))
                            .text_color(t.text_muted)
                            .child(config_file),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(8.))
                            .child(small_button(
                                "open-app-config-dir",
                                "打开目录",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.open_config_dir(cx);
                                }),
                            ))
                            .child(small_button(
                                "save-app-settings",
                                "保存设置",
                                ButtonKind::Filled,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    match this.settings.save() {
                                        Ok(()) => this.notify_ok("应用设置已保存"),
                                        Err(error) => this.notify_error(error),
                                    }
                                    cx.notify();
                                }),
                            ))
                            .child(small_button(
                                "reset-app-settings",
                                "恢复默认",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.reset_app_settings(window, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_faint)
                            .child("恢复默认只重置启动器外观与启动参数，不会清除游戏目录与已下载文件。"),
                    ),
            )
            .child(self.render_icons_settings(t, cx))
    }

    fn render_icons_settings(&self, t: Palette, cx: &mut Context<Self>) -> gpui_kit::Div {
        let busy = self.icons_full_busy || self.stats_icons_busy;
        let summary_text = match self.icons_summary {
            Some(summary) => {
                let mut text =
                    format!("已缓存 {} 个 · 缺失 {} 个", summary.cached, summary.missing);
                if summary.failed > 0 {
                    text.push_str(&format!(" · 失败 {}", summary.failed));
                }
                text
            }
            None => "尚未统计缓存状态".to_string(),
        };
        card(t)
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section_title(
                t,
                "图标资源",
                "角色、武器、信物、层背景、每日图标与抽卡图标缓存",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(12.5))
                                    .text_color(t.text_secondary)
                                    .child(summary_text),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(t.text_muted)
                                    .child("下载走本机网络，离线时保留已有缓存。"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(small_button(
                                "icons-refresh-summary",
                                "刷新状态",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.refresh_icons_summary(cx);
                                }),
                            ))
                            .child(small_button(
                                "icons-sync",
                                if busy {
                                    "正在校验并补齐…"
                                } else {
                                    "校验并补齐"
                                },
                                ButtonKind::Filled,
                                t,
                                busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.start_icons_sync(cx);
                                }),
                            )),
                    ),
            )
            .when(busy, |panel| {
                panel.child(soft_card(t).px(px(14.)).py(px(11.)).child(
                    crate::components::icon_progress_bar(
                        t,
                        self.icons_progress.unwrap_or_default(),
                        self.wave_phase,
                        self.wave_motion_allowed(),
                        true,
                    ),
                ))
            })
            .when_some(self.icons_result.clone(), |panel, result| {
                panel.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_secondary)
                        .child(result),
                )
            })
    }

    pub(crate) fn render_ww_config(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let config_file = self
            .config
            .as_ref()
            .and_then(|snapshot| snapshot.config_file.clone())
            .unwrap_or_else(|| "通过 ww-manager 查询".into());
        let Some(config) = &self.config else {
            return card(t)
                .p(px(22.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(section_title(
                    t,
                    "ww-manager 配置",
                    "会随 ww-manager 版本提供 config list / set / unset",
                ))
                .child(div().text_size(px(13.)).text_color(t.text_muted).child(
                    if self.config_busy {
                        "正在读取 ww-manager 配置…"
                    } else {
                        "尚未读取到配置，点击刷新重试。"
                    },
                ))
                .child(icon_text_button(
                    "config-refresh",
                    "读取配置",
                    AppIcon::Refresh,
                    ButtonKind::Tonal,
                    t,
                    self.config_busy,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_config(cx)),
                ));
        };
        card(t)
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(section_title(
                        t,
                        "ww-manager 配置",
                        format!("配置文件：{config_file}"),
                    ))
                    .child(icon_text_button(
                        "config-refresh",
                        "刷新",
                        AppIcon::Refresh,
                        ButtonKind::Outline,
                        t,
                        self.config_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_config(cx)),
                    )),
            )
            .children(config.items.iter().map(|item| {
                let key = item.key.clone();
                let key_for_edit = key.clone();
                let key_for_reset = key.clone();
                let value = crate::model::display_value(&item.value);
                let source_label = match item.source.as_str() {
                    "user" | "config" => "用户配置",
                    "env" => "环境变量",
                    "default" => "默认值",
                    other => other,
                };
                let source_color = match item.source.as_str() {
                    "user" | "config" => t.accent,
                    "env" => t.gold,
                    _ => t.text_faint,
                };
                let value_color = if item.value.is_null() {
                    t.text_faint
                } else {
                    t.text
                };
                soft_card(t)
                    .px(px(16.))
                    .py(px(13.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(key.clone()),
                            )
                            .child(tag(t, source_label.to_string(), source_color))
                            .child(div().flex_1())
                            .child(small_button(
                                format!("cfg-edit-{key}"),
                                "编辑",
                                ButtonKind::Tonal,
                                t,
                                self.config_mutating,
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.open_config_editor(&key_for_edit, window, cx);
                                }),
                            ))
                            .child(small_button(
                                format!("cfg-reset-{key}"),
                                "重置",
                                ButtonKind::Outline,
                                t,
                                self.config_mutating || item.source == "default",
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.reset_config_key(&key_for_reset, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(item.description.clone()),
                    )
                    .child(
                        div()
                            .rounded(px(10.))
                            .bg(t.input)
                            .border_1()
                            .border_color(t.border_soft)
                            .px(px(12.))
                            .py(px(8.))
                            .font_family(crate::app::data_font())
                            .text_size(px(11.5))
                            .text_color(value_color)
                            .child(value),
                    )
            }))
    }
}
