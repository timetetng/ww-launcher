use super::*;

impl LauncherView {
    pub(super) fn render_modal_backend(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let installed = self.backend.is_some();
        let connected = self.status.is_some();
        let busy = self.tool_updating;
        let checking = self.update_check_busy;
        let version = self
            .status
            .as_ref()
            .and_then(|status| status.tool_version.clone())
            .or_else(|| {
                self.update_check
                    .as_ref()
                    .and_then(|check| check.tool_version.clone())
            })
            .unwrap_or_else(|| "—".into());
        let latest = self
            .update_check
            .as_ref()
            .and_then(|check| check.latest_tool_version.clone())
            .or_else(|| {
                self.status
                    .as_ref()
                    .and_then(|status| status.latest_tool_version.clone())
            })
            .unwrap_or_else(|| {
                if checking {
                    "检查中…".into()
                } else {
                    "未知".into()
                }
            });
        let update_available = self
            .status
            .as_ref()
            .is_some_and(|status| status.update_available)
            || self
                .update_check
                .as_ref()
                .is_some_and(|check| check.tool_update_available);
        let state_text = if !installed {
            "未连接".to_string()
        } else if update_available {
            format!("有新版本 {latest}")
        } else if connected || self.update_check.is_some() {
            "已连接 · 最新".to_string()
        } else {
            "正在读取…".to_string()
        };
        let program = BackendConfig::default().program;
        let managed_backend = ww_launcher::managed::is_managed(std::path::Path::new(&program));
        let game_dir = self
            .status
            .as_ref()
            .and_then(|status| status.game_dir.clone())
            .or_else(|| self.effective_path().map(|path| path.display().to_string()))
            .unwrap_or_else(|| "未设置".into());
        let error = self.backend_error.clone();
        card(t)
            .w(px(560.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(icon(AppIcon::Refresh, 18., t.accent))
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child("ww-manager 后端"),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(19.))
                    .text_color(t.text_muted)
                    .child("启动器通过 ww-manager 读取状态并执行更新；不会自动升级。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.))
                    .child(backend_fact(
                        t,
                        "状态",
                        state_text,
                        update_available || !installed,
                    ))
                    .child(backend_fact(t, "当前版本", version, false)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.))
                    .child(backend_fact(
                        t,
                        "最新版本",
                        latest.clone(),
                        update_available,
                    ))
                    .child(backend_fact(t, "后端命令", program, false)),
            )
            .child(backend_fact(t, "游戏目录", game_dir, false))
            .when_some(error, |dialog, error| {
                dialog.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap(px(7.))
                        .child(icon(AppIcon::Warning, 14., t.error))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .text_size(px(11.5))
                                .line_height(px(18.))
                                .text_color(t.error)
                                .child(error),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(small_button(
                        "backend-github",
                        "GitHub",
                        ButtonKind::Outline,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.open_github(cx);
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .when(!installed, |row| {
                                row.child(small_button(
                                    "backend-reconnect",
                                    "重新连接",
                                    ButtonKind::Filled,
                                    t,
                                    busy,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.reconnect_backend(cx);
                                    }),
                                ))
                            })
                            .child(small_button(
                                "backend-check",
                                if checking {
                                    "检查中…"
                                } else {
                                    "检查更新"
                                },
                                ButtonKind::Outline,
                                t,
                                busy || checking || !installed,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.check_updates_manual(cx);
                                }),
                            ))
                            .when(installed && (update_available || managed_backend), |row| {
                                let label = if busy {
                                    "正在更新…".to_string()
                                } else if update_available
                                    && latest != "未知"
                                    && latest != "检查中…"
                                {
                                    format!("更新到 {latest}")
                                } else {
                                    "更新 ww-manager".to_string()
                                };
                                row.child(small_button(
                                    "backend-update",
                                    label,
                                    ButtonKind::Filled,
                                    t,
                                    busy || checking,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.start_tool_update(cx);
                                    }),
                                ))
                            })
                            .child(small_button(
                                "backend-close",
                                "关闭",
                                ButtonKind::Outline,
                                t,
                                busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.close_modal(cx);
                                }),
                            )),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_modal_edit_update_mirror(
        &self,
        t: Palette,
        field: &UpdateMirrorField,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let field = *field;
        let (title, description) = match field {
            crate::app::UpdateMirrorField::Github => (
                "自定义 GitHub 代理前缀",
                "用于下载 uv 发布包和 Python 解释器，例如 https://ghfast.top/。留空时使用内置镜像；仅自动或镜像渠道生效。",
            ),
            crate::app::UpdateMirrorField::Pypi => (
                "自定义 PyPI 索引",
                "用于安装和更新 ww-manager 及其 Python 依赖，例如 https://mirrors.aliyun.com/pypi/simple/。留空时使用内置镜像；仅自动或镜像渠道生效。",
            ),
        };
        card(t)
            .w(px(500.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(20.))
                    .text_color(t.text_muted)
                    .child(description),
            )
            .child(
                div()
                    .rounded(px(12.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.border)
                    .px(px(10.))
                    .py(px(6.))
                    .child(
                        Input::new(&self.text_input)
                            .id("update-mirror-input")
                            .w_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(small_button(
                        "update-mirror-cancel",
                        "取消",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.close_modal(cx);
                        }),
                    ))
                    .child(small_button(
                        "update-mirror-save",
                        "保存",
                        ButtonKind::Filled,
                        t,
                        false,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.save_update_mirror(field, cx);
                        }),
                    )),
            )
            .into_any_element()
    }
}
