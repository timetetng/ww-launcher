use gpui_kit::prelude::*;
use gpui_kit::{ClickEvent, FontWeight, div, px};

use crate::app::{LauncherView, ProgressView, TIER_LABELS};
use crate::components::{
    ButtonKind, glass, hline, icon_text_button, progress_bar, small_button, tag,
};
use crate::icons::{AppIcon, icon};
use crate::model::format_bytes;
use crate::theme::Palette;

impl LauncherView {
    pub(crate) fn render_home(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let home_progress = self.effective_progress();
        let show_logs = !self.logs.is_empty();

        div()
            .size_full()
            .relative()
            .child(
                div()
                    .absolute()
                    .left(px(24.))
                    .bottom(px(24.))
                    .w(px(356.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .when_some(home_progress, |column, progress| {
                        column.child(self.render_home_progress(t, &progress, cx))
                    })
                    .when(show_logs, |column| {
                        column.child(self.render_home_activity(t))
                    })
                    .child(self.render_home_status(t, cx)),
            )
            .child(
                div()
                    .absolute()
                    .right(px(24.))
                    .bottom(px(24.))
                    .w(px(392.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(self.render_servers(t, cx))
                    .child(self.render_launch_card(t, cx)),
            )
    }

    fn render_home_status(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.as_ref();
        let server = self.servers.get(self.selected_server);
        let version = status
            .and_then(|status| status.game_version.clone())
            .or_else(|| server.map(|server| server.version.clone()))
            .unwrap_or_else(|| "—".into());
        let active_tier = status
            .and_then(|status| status.active_tier.clone())
            .or_else(|| {
                self.resources.as_ref().and_then(|rows| {
                    rows.iter()
                        .find(|row| row.active)
                        .map(|row| row.tier.clone())
                })
            });
        let (tier_key, tier_name) = TIER_LABELS
            .iter()
            .find(|(key, _)| {
                active_tier
                    .as_deref()
                    .is_some_and(|tier| tier.eq_ignore_ascii_case(key))
            })
            .copied()
            .unwrap_or(("SD", "流畅"));
        let active = self.setup.as_ref().is_some_and(|setup| setup.game_exists);
        let path = self
            .effective_path()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "尚未设置游戏目录".into());
        let current_server = status
            .and_then(|status| status.server.as_deref())
            .and_then(|key| self.servers.iter().find(|server| server.key == key))
            .map(|server| server.name)
            .unwrap_or("—");
        let tool = status
            .and_then(|status| status.tool_version.as_deref())
            .unwrap_or("—");
        let latest = self
            .update_check
            .as_ref()
            .and_then(|check| check.game_latest_version.clone())
            .unwrap_or_else(|| {
                if self.update_check_busy {
                    "检查中…".into()
                } else {
                    "—".into()
                }
            });
        let disk = status
            .and_then(|status| status.disk_free_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        let cache = status
            .and_then(|status| status.cache_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        let tool_update = status.is_some_and(|status| status.update_available)
            || self
                .update_check
                .as_ref()
                .is_some_and(|check| check.tool_update_available);
        let note = if let Some(status) = status {
            if !active {
                "未检测到游戏本体，请先在安装引导中完成配置。".to_string()
            } else if self.stopping_game {
                "正在关闭游戏与相关后台进程…".to_string()
            } else if self.launching {
                "正在启动游戏，请稍候…".to_string()
            } else if self.game_running {
                "游戏正在运行，点击右侧按钮可关闭游戏进程。".to_string()
            } else if !status.incomplete.is_empty() {
                "当前档位有未完成的更新，可稍后运行校验修复。".to_string()
            } else {
                "一切就绪，可直接进入游戏，也可先选择其他服务器。".to_string()
            }
        } else if let Some(error) = &self.backend_error {
            format!("后端状态异常：{error}")
        } else {
            "正在读取 ww-manager 状态…".to_string()
        };
        let note_color = if status.is_none() || !active {
            t.text_muted
        } else {
            t.text_secondary
        };

        glass(t)
            .w_full()
            .p(px(18.))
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
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .child(div().size(px(7.)).rounded_full().bg(if active {
                                t.success
                            } else {
                                t.gold
                            }))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_secondary)
                                    .child(if active { "当前在航" } else { "未安装" }),
                            ),
                    )
                    .child(icon_text_button(
                        "refresh-status-btn",
                        "刷新",
                        AppIcon::Refresh,
                        ButtonKind::Text,
                        t,
                        self.status_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_status(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(38.))
                            .line_height(px(40.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(version),
                    )
                    .child(
                        div()
                            .id("home-tier-menu")
                            .h(px(28.))
                            .px(px(11.))
                            .rounded_full()
                            .bg(t.accent.opacity(0.16))
                            .border_1()
                            .border_color(t.accent.opacity(0.42))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .hover(move |style| {
                                style
                                    .bg(t.chip_hover)
                                    .border_color(t.accent.opacity(0.7))
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.tier_open = !this.tier_open;
                                if this.tier_open && this.effective_path().is_some() {
                                    this.refresh_resources(cx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(11.5))
                                    .text_color(t.accent)
                                    .child(format!("{tier_key} · {tier_name}")),
                            )
                            .child(icon(AppIcon::ChevronDown, 12., t.accent)),
                    )
                    .when(!active, |row| row.child(tag(t, "未安装", t.gold))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(18.))
                    .child(self.home_fact(t, "当前", current_server.to_string(), t.text_secondary))
                    .child(self.home_fact(
                        t,
                        "工具",
                        tool.to_string(),
                        if tool_update {
                            t.gold
                        } else {
                            t.text_secondary
                        },
                    ))
                    .child(self.home_fact(t, "最新", latest, t.text_secondary)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(AppIcon::Folder, 12., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(crate::app::data_font())
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(path),
                    ),
            )
            .child(hline(t))
            .child(div().text_size(px(11.5)).text_color(note_color).child(note))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(icon(AppIcon::HardDrive, 12., t.success))
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .child(disk),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(icon(AppIcon::Package, 12., t.gold))
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(10.5))
                                            .text_color(t.text_secondary)
                                            .child(cache),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.))
                            .child(small_button(
                                "home-log-lookup",
                                "抽卡记录",
                                ButtonKind::Text,
                                t,
                                self.log_busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.request_log(cx)),
                            ))
                            .child(small_button(
                                "home-check-updates",
                                if self.update_check_busy {
                                    "检查中…"
                                } else {
                                    "检查更新"
                                },
                                ButtonKind::Text,
                                t,
                                self.update_check_busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.check_updates_manual(cx);
                                }),
                            )),
                    ),
            )
    }

    fn home_fact(
        &self,
        t: Palette,
        label: &'static str,
        value: String,
        color: gpui_kit::Hsla,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(t.text_faint)
                    .child(label),
            )
            .child(
                div()
                    .font_family(crate::app::data_font())
                    .text_size(px(11.5))
                    .text_color(color)
                    .child(value),
            )
    }

    fn render_home_progress(
        &self,
        t: Palette,
        progress: &ProgressView,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let style = self.progress_style();
        let animate = self.wave_motion_allowed();
        let phase = self.wave_phase;
        glass(t)
            .w_full()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .text_ellipsis()
                            .child(self.progress_title(progress)),
                    )
                    .when(self.cancel_available(), |row| {
                        row.child(small_button(
                            "home-progress-cancel",
                            if self.cancel_requested {
                                "正在取消…"
                            } else {
                                "取消"
                            },
                            ButtonKind::Outline,
                            t,
                            self.cancel_requested,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_cancel(cx);
                            }),
                        ))
                    }),
            )
            .child(progress_bar(t, Some(progress), phase, style, animate, true, false))
    }

    fn render_home_activity(&self, t: Palette) -> impl IntoElement {
        let recent_logs: Vec<_> = self.logs.iter().rev().take(4).collect();
        glass(t)
            .w_full()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .child(icon(AppIcon::Terminal, 13., t.text_muted))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child("运行日志"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child(format!("最近 {}", recent_logs.len())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(recent_logs.into_iter().rev().map(|log| {
                        let color = match log.source {
                            "game" => t.success,
                            "runtime" => t.gold,
                            "ww-manager" => t.accent,
                            "download" | "launcher" => t.text_secondary,
                            _ => t.text_muted,
                        };
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(6.))
                            .items_center()
                            .child(
                                div()
                                    .flex_none()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(9.5))
                                    .text_color(color)
                                    .child(format!("[{}]", log.source)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .font_family(crate::app::data_font())
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(log.message.clone()),
                            )
                    })),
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

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .when_some(update_offer, |column, (version, hint)| {
                column.child(
                    glass(t)
                        .id("home-update-offer")
                        .px(px(14.))
                        .py(px(9.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .hover(move |style| {
                            style
                                .bg(t.chip_hover)
                                .border_color(t.accent.opacity(0.6))
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_game_update(cx);
                        }))
                        .child(icon(AppIcon::Download, 13., t.gold))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .font_family(crate::app::data_font())
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.gold)
                                        .child(format!("可更新 · {version}")),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(t.text_faint)
                                        .text_ellipsis()
                                        .child(hint),
                                ),
                        )
                        .child(icon(AppIcon::ChevronRight, 13., t.gold)),
                )
            })
            .child(
                div()
                    .id("launch-button")
                    .h(px(86.))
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
                                style
                                    .bg(t.accent_hover)
                                    .border_color(t.accent)
                                    .shadow(vec![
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
                                    .font_family(crate::app::data_font())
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
