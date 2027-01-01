use super::*;

impl LauncherView {
    pub(super) fn render_onboarding_backend(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let ready = self.backend.is_some();
        let installed = self.backend_install_running;
        let locked = self.onboarding_locked();
        let program = BackendConfig::default().program;
        let version = self
            .status
            .as_ref()
            .and_then(|status| status.tool_version.clone());
        let note = self.onboarding.note.clone();
        let backend_error = self.backend_error.clone();

        let mut section = div().flex().flex_col().gap(px(12.));
        if ready {
            let managed_copy = managed::is_managed(Path::new(&program));
            let mut summary = if let Some(version) = version {
                format!("已连接 ww-manager {version}")
            } else {
                "已找到 ww-manager".to_string()
            };
            if managed_copy {
                summary.push_str("，运行在启动器托管的数据目录。");
            } else {
                summary.push_str("（使用本机已有安装）。");
            }
            section = section.child(check_copy(t, summary)).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("后端命令"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(crate::app::data_font())
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(program),
                    )
                    .child(small_button(
                        "onboarding-backend-reconnect",
                        "重新连接",
                        ButtonKind::Outline,
                        t,
                        locked,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.reconnect_backend(cx);
                        }),
                    )),
            );
        } else {
            section = section
                .child(paragraph(
                    t,
                    "尚未连接 ww-manager。启动器会下载官方 uv，再由它把 ww-manager 和 Python 3.13 装进启动器自己的数据目录，不影响系统里的其他工具。",
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .child(small_button(
                            "onboarding-backend-install",
                            if installed {
                                "正在安装 ww-manager…"
                            } else {
                                "一键安装 ww-manager"
                            },
                            ButtonKind::Filled,
                            t,
                            locked,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.start_backend_install(cx);
                            }),
                        ))
                        .when(installed, |row| {
                            row.child(small_button(
                                "onboarding-backend-cancel",
                                "取消安装",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.cancel_backend_install(cx);
                                }),
                            ))
                        }),
                );
            if !note.is_empty() {
                section = section.child(
                    div()
                        .rounded(px(12.))
                        .bg(t.surface_dim)
                        .border_1()
                        .border_color(t.border_soft)
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .text_color(if installed { t.accent } else { t.text_muted })
                        .child(note),
                );
            }
            if let Some(error) = backend_error {
                section = section.child(hint(t, format!("当前后端错误：{error}")));
            }
        }
        section.into_any_element()
    }
}
