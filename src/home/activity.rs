use super::*;

impl LauncherView {
    pub(super) fn render_home_activity(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let running = self.activity_engaged();
        let status_label = if self.activity_error {
            "出错"
        } else if running {
            "进行中"
        } else {
            "已完成"
        };
        let status_color = if self.activity_error {
            t.error
        } else {
            t.accent
        };
        let leaving = self.activity_leaving_until.is_some();
        let animate = !self.settings.reduce_motion;
        let seq = self.activity_anim_seq;

        let card = rail_panel(t, t.border_soft)
            .flex()
            .flex_col()
            .pb(px(12.))
            .child(
                panel_heading()
                    .child(
                        panel_title(t)
                            .child(icon(AppIcon::Terminal, 15., t.accent))
                            .child("运行记录")
                            .child(
                                div()
                                    .px(px(7.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(status_color.opacity(if self.activity_error {
                                        0.42
                                    } else {
                                        0.34
                                    }))
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(status_color)
                                    .child(status_label),
                            ),
                    )
                    .child(
                        div()
                            .id("home-activity-clear")
                            .px(px(7.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .cursor_pointer()
                            .hover(move |style| style.bg(t.row_hover).text_color(t.text))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.clear_activity(cx);
                            }))
                            .child("清空"),
                    ),
            )
            .when(self.logs.is_empty(), |panel| {
                panel.child(
                    div()
                        .mt(px(9.))
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child("准备就绪。开始一次启动或处理后，这里会实时显示过程。"),
                )
            })
            .when(!self.logs.is_empty(), |panel| {
                panel.child(
                    div()
                        .id("home-activity-list")
                        .mt(px(9.))
                        .max_h(px(150.))
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .children(self.logs.iter().map(|log| {
                            let (text_color, weight, time_color) = match log.tone {
                                LogTone::Command => (t.accent, FontWeight::NORMAL, t.text_muted),
                                LogTone::Success => {
                                    (t.accent_hover, FontWeight::NORMAL, t.text_muted)
                                }
                                LogTone::Warn => (t.gold, FontWeight::NORMAL, t.text_muted),
                                LogTone::Error => (t.error, FontWeight::SEMIBOLD, t.error),
                                LogTone::Default => {
                                    (t.text_secondary, FontWeight::NORMAL, t.text_muted)
                                }
                            };
                            div()
                                .flex()
                                .flex_row()
                                .items_start()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .flex_none()
                                        .w(px(52.))
                                        .font_family(data_font())
                                        .text_size(px(10.))
                                        .line_height(px(17.))
                                        .text_color(time_color)
                                        .child(log.time.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .text_size(px(11.))
                                        .line_height(px(17.))
                                        .font_weight(weight)
                                        .text_color(text_color)
                                        .child(log.message.clone()),
                                )
                        })),
                )
            });

        let animation = if animate && leaving {
            motion::activity_leave_animation()
        } else {
            motion::activity_enter_animation()
        };
        card.with_animation(
            ElementId::named_usize(
                "home-activity-anim",
                (seq as usize).saturating_mul(2) + usize::from(leaving),
            ),
            animation,
            move |el, delta| {
                if !animate {
                    return el;
                }
                let delta = delta.clamp(0.0, 1.0);
                if leaving {
                    el.opacity(1.0 - delta).relative().top(px(delta * 8.0))
                } else {
                    el.opacity(delta).relative().top(px((1.0 - delta) * 8.0))
                }
            },
        )
    }

    pub(crate) fn render_servers(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let active_index = self
            .status
            .as_ref()
            .and_then(|status| status.server.as_deref())
            .and_then(|key| self.servers.iter().position(|server| server.key == key));
        glass(t)
            .w_full()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child("选择服务器"),
                    )
                    .when(
                        self.selected_server != active_index.unwrap_or(usize::MAX),
                        |row| {
                            row.child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(t.text_faint)
                                    .child("点击切换服务器"),
                            )
                        },
                    ),
            )
            .child(div().flex().flex_row().gap(px(8.)).children(
                self.servers.iter().enumerate().map(|(index, server)| {
                    let selected = index == self.selected_server;
                    let is_active = active_index == Some(index);
                    div()
                        .id(("server", index))
                        .flex_1()
                        .min_w(px(0.))
                        .rounded(px(14.))
                        .border_1()
                        .border_color(if selected {
                            t.selected_border
                        } else {
                            t.border_soft
                        })
                        .when(selected, |card| card.bg(t.selected))
                        .when(!selected, |card| card.bg(t.row_hover))
                        .px(px(11.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(5.))
                        .cursor_pointer()
                        .hover(move |style| {
                            style
                                .bg(if selected { t.selected } else { t.chip_hover })
                                .border_color(t.accent.opacity(0.55))
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select_server(index, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .child(div().size(px(6.)).rounded_full().bg(server.color))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(server.name),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(if selected || is_active {
                                    t.accent
                                } else {
                                    t.text_faint
                                })
                                .child(if is_active {
                                    "当前在航"
                                } else if selected {
                                    "已选择"
                                } else {
                                    "点击选择"
                                }),
                        )
                }),
            ))
    }

    pub(crate) fn render_launch_card(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let running = self.game_running;
        let can_launch = !self.launching && !self.stopping_game && !running;
        let server_name = self
            .servers
            .get(self.selected_server)
            .map(|server| server.name)
            .unwrap_or("—");
        let version = self
            .status
            .as_ref()
            .and_then(|status| status.game_version.clone())
            .or_else(|| {
                self.servers
                    .get(self.selected_server)
                    .map(|server| server.version.clone())
            })
            .unwrap_or_else(|| "—".into());
        let update_offer = self.game_update_offer();
        let update_predownload = self.update_check.as_ref().is_some_and(|check| {
            check.game_update_predownload && check.game_update_release_kind != "patch"
        });

        div()
            .flex()
            .flex_row()
            .gap(px(10.))
            .when_some(update_offer, |row, (version, _hint)| {
                let sub = if update_predownload {
                    "可预下载"
                } else {
                    "可更新"
                };
                let label = if update_predownload {
                    format!("预下载 {version}")
                } else {
                    format!("更新 {version}")
                };
                row.child(
                    div()
                        .id("home-update-offer")
                        .h(px(86.))
                        .px(px(12.))
                        .rounded(px(16.))
                        .border_1()
                        .border_color(t.accent.opacity(0.45))
                        .bg(t.accent.opacity(0.12))
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .hover(move |style| {
                            style
                                .bg(t.accent.opacity(0.2))
                                .border_color(t.accent.opacity(0.8))
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_game_update(cx);
                        }))
                        .child(icon(AppIcon::Download, 18., t.text))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_secondary)
                                        .child(sub),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(label),
                                ),
                        )
                        .child(icon(AppIcon::ChevronDown, 15., t.text_secondary)),
                )
            })
            .child(
                div()
                    .id("launch-button")
                    .h(px(86.))
                    .flex_1()
                    .min_w(px(0.))
                    .px(px(24.))
                    .rounded(px(26.))
                    .bg(if running { t.error } else { t.accent })
                    .border_1()
                    .border_color(if running {
                        t.on_accent.opacity(0.28)
                    } else {
                        t.accent_hover.opacity(0.6)
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .when(running, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |style| {
                                style
                                    .bg(t.error.opacity(0.86))
                                    .border_color(t.on_accent.opacity(0.55))
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.ask_stop_game(cx);
                            }))
                    })
                    .when(can_launch, |button| {
                        button
                            .cursor_pointer()
                            .hover(move |style| {
                                style.bg(t.accent_hover).border_color(t.accent).shadow(vec![
                                    gpui_kit::BoxShadow::new(
                                        px(0.),
                                        px(22.),
                                        t.accent_hover.opacity(0.68),
                                    )
                                    .blur_radius(px(44.))
                                    .spread_radius(px(-20.)),
                                ])
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.launch_game(cx);
                            }))
                    })
                    .when(!can_launch && !running, |button| button.opacity(0.6))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(11.5))
                                    .text_color(t.on_accent.opacity(0.78))
                                    .child(format!("{server_name} · {version}")),
                            )
                            .child(
                                div()
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.on_accent)
                                    .child(if self.stopping_game {
                                        "正在关闭…"
                                    } else if self.launching {
                                        "正在启动…"
                                    } else if running {
                                        "正在运行"
                                    } else {
                                        "进入游戏"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .size(px(44.))
                            .rounded_full()
                            .border_1()
                            .border_color(t.on_accent.opacity(0.28))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if running || self.stopping_game {
                                    AppIcon::Close
                                } else if self.launching {
                                    AppIcon::Refresh
                                } else {
                                    AppIcon::ChevronRight
                                },
                                20.,
                                t.on_accent,
                            )),
                    ),
            )
    }
}
