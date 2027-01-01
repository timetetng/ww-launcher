use super::*;

impl LauncherView {
    pub(super) fn render_home_progress(
        &self,
        t: Palette,
        progress: &ProgressView,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let style = self.progress_style();
        let animate_wave = self.wave_motion_allowed();
        let phase = self.wave_phase;
        let animate_spin = !self.settings.reduce_motion;
        let determinate = progress.determinate();
        let processing = progress.is_processing();
        let percent = progress.percent();
        let percent_label = if determinate {
            format!("{percent:.1}%")
        } else if processing {
            "处理中".into()
        } else {
            "获取中".into()
        };
        let label = {
            let title = self.progress_title(progress);
            let trimmed = title.trim();
            if trimmed.is_empty() {
                "下载更新".to_string()
            } else {
                trimmed.to_string()
            }
        };
        let completed = progress.completed.max(0.0).round() as u64;
        let total = progress.total.filter(|total| *total > 0.0);
        let total_bytes = total.unwrap_or(0.0).max(0.0).round() as u64;
        let speed_text = if processing {
            "处理中".to_string()
        } else {
            format_speed(progress.speed.unwrap_or(0.0))
        };
        let amount_text = if determinate {
            format!(
                "{} / {}",
                format_bytes(completed as f64),
                format_bytes(total_bytes as f64)
            )
        } else {
            format!("已下载 {} · 大小待确认", format_bytes(completed as f64))
        };
        let eta_seconds = if processing {
            None
        } else if determinate {
            progress
                .speed
                .filter(|speed| speed.is_finite() && *speed > 1.0)
                .and_then(|speed| {
                    (total_bytes > completed).then_some((total_bytes - completed) as f64 / speed)
                })
        } else {
            None
        };
        let eta_text = if processing {
            "等待完成".to_string()
        } else if determinate {
            format!("约 {}", format_eta(eta_seconds))
        } else {
            "大小确认中".to_string()
        };
        let file = progress
            .file
            .as_deref()
            .map(str::trim)
            .filter(|file| !file.is_empty())
            .unwrap_or("正在准备下载…")
            .to_string();
        let cancel_label = if self.cancel_requested {
            "正在取消…"
        } else {
            self.cancel_action_label(progress)
        };

        rail_panel(t, t.border_soft)
            .flex()
            .flex_col()
            .child(
                panel_heading()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(panel_icon(
                                if processing {
                                    AppIcon::LoaderCircle
                                } else {
                                    AppIcon::Download
                                },
                                15.,
                                t.accent,
                                processing,
                                animate_spin,
                            ))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(label),
                            ),
                    )
                    .child(
                        div()
                            .font_family(data_font())
                            .text_size(px(if determinate { 21. } else { 13. }))
                            .line_height(px(if determinate { 21. } else { 16. }))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent_hover)
                            .child(percent_label),
                    ),
            )
            .child(
                div()
                    .mt(px(11.))
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(if processing {
                        "正在校验或处理下载内容"
                    } else {
                        "正在下载更新内容"
                    }),
            )
            .child(
                div().mt(px(13.)).w_full().child(progress_meter(
                    t,
                    Some(progress),
                    phase,
                    style,
                    animate_wave,
                    true,
                )),
            )
            .child(
                div()
                    .mt(px(9.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .child(icon(AppIcon::Gauge, 13., t.gold))
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.gold)
                                    .child(speed_text),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(amount_text),
                    )
                    .child(
                        div()
                            .ml_auto()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .child(icon(AppIcon::Timer, 12., t.text_muted))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(eta_text),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(9.))
                    .font_family(data_font())
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(file),
            )
            .child(panel_note(
                t,
                "可直接启动当前服务器；进入游戏或关闭窗口会先暂停下载并保存进度，下次打开仍可继续。",
            ))
            .when(self.cancel_available(), |panel| {
                panel.child(
                    div()
                        .mt(px(10.))
                        .flex()
                        .flex_row()
                        .justify_end()
                        .child(panel_button(
                            "home-progress-cancel",
                            cancel_label,
                            RailButtonKind::Line,
                            t,
                            self.cancel_requested,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_cancel(cx);
                            }),
                        )),
                )
            })
    }

    pub(super) fn render_home_resume(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let Some(pending) = &self.pending_download else {
            return div();
        };
        let progress = &pending.progress;
        let percent = if progress.total_bytes > 0 {
            (progress.completed_bytes as f64 / progress.total_bytes as f64 * 100.0)
                .clamp(0.0, 100.0)
        } else {
            progress.percent.clamp(0.0, 100.0)
        };
        let updating = pending.action == "incremental-download";
        let label = {
            let trimmed = pending.label.trim();
            if trimmed.is_empty() {
                "下载".to_string()
            } else {
                trimmed.to_string()
            }
        };
        let amount = if progress.total_bytes > 0 {
            format!(
                "{} / {}",
                format_bytes(progress.completed_bytes as f64),
                format_bytes(progress.total_bytes as f64)
            )
        } else {
            format_bytes(progress.completed_bytes as f64)
        };
        let busy = self.resume_busy;
        let track_width = RAIL_INNER_WIDTH * (percent / 100.0) as f32;

        rail_panel(t, t.border_soft)
            .flex()
            .flex_col()
            .child(
                panel_heading()
                    .child(
                        panel_title(t)
                            .child(icon(AppIcon::History, 15., t.accent))
                            .child(if updating {
                                "更新已暂停"
                            } else {
                                "已保存下载断点"
                            }),
                    )
                    .child(
                        div()
                            .font_family(data_font())
                            .text_size(px(21.))
                            .line_height(px(21.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.accent_hover)
                            .child(format!("{percent:.1}%")),
                    ),
            )
            .child(
                div()
                    .mt(px(11.))
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(format!("继续上次的「{label}」？")),
            )
            .child(
                div()
                    .mt(px(6.))
                    .text_size(px(12.5))
                    .line_height(px(20.6))
                    .text_color(t.text_secondary)
                    .child(format!(
                        "上次停在 {percent:.1}%（{amount}）。下载已停止，进度已保存。"
                    )),
            )
            .child(
                div()
                    .mt(px(10.))
                    .h(px(6.))
                    .w_full()
                    .rounded_full()
                    .bg(t.accent.opacity(0.14))
                    .child(
                        div()
                            .h(px(6.))
                            .w(px(track_width))
                            .rounded_full()
                            .bg(t.accent),
                    ),
            )
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(7.))
                    .child(panel_button(
                        "home-resume-continue",
                        if busy {
                            "正在继续…"
                        } else if updating {
                            "继续更新"
                        } else {
                            "继续下载"
                        },
                        RailButtonKind::Solid,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.resume_pending_download(cx);
                        }),
                    ))
                    .child(panel_button(
                        "home-resume-later",
                        "稍后继续",
                        RailButtonKind::Line,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.resume_later(cx);
                        }),
                    ))
                    .child(div().flex_1())
                    .child(panel_button(
                        "home-resume-discard",
                        "丢弃进度",
                        RailButtonKind::Danger,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.discard_pending_download(cx);
                        }),
                    )),
            )
            .child(panel_note(
                t,
                if updating {
                    "继续后只写入下载缓存，不会改动游戏文件；稍后或关闭窗口都不会丢失进度。"
                } else {
                    "继续后会接着完成上次的切换或校验下载；稍后或关闭窗口都会保留进度。"
                },
            ))
    }

    pub(super) fn render_home_ready(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let plan = &self.update_plan;
        let predownload = self.plan_is_predownload() && plan.release_kind != "patch";
        let target = if plan.target_version.trim().is_empty() {
            "新版本".to_string()
        } else {
            plan.target_version.clone()
        };
        let from = if plan.from_version.trim().is_empty() {
            "当前版本".to_string()
        } else {
            plan.from_version.clone()
        };
        let mut meta = format!("{from} → {target}");
        if !plan.tier.trim().is_empty() {
            meta.push_str(&format!(" · {}", plan.tier.to_uppercase()));
        }
        if !plan.server.trim().is_empty() {
            meta.push_str(&format!(" · {}", plan.server));
        }
        rail_panel(t, t.accent.opacity(0.32))
            .flex()
            .flex_col()
            .child(
                panel_heading()
                    .child(
                        panel_title(t)
                            .child(icon(AppIcon::Check, 15., t.accent))
                            .child("更新已就绪"),
                    )
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(7.))
                            .border_1()
                            .border_color(t.gold.opacity(0.35))
                            .bg(t.gold.opacity(0.07))
                            .font_family(data_font())
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.gold)
                            .child(target.clone()),
                    ),
            )
            .child(
                div()
                    .mt(px(11.))
                    .text_size(px(15.))
                    .line_height(px(21.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(format!(
                        "{target} {}",
                        if predownload {
                            "预下载已完成"
                        } else {
                            "更新已下载"
                        }
                    )),
            )
            .child(
                div()
                    .mt(px(7.))
                    .text_size(px(12.5))
                    .line_height(px(20.6))
                    .text_color(t.text_secondary)
                    .child(if predownload {
                        "更新内容已下载到本机。版本正式开放后、关闭游戏时即可安装，当前版本仍可正常游玩。"
                    } else {
                        "更新内容已下载到本机。关闭游戏后即可安装，当前版本仍可正常进入游戏。"
                    }),
            )
            .child(
                div()
                    .mt(px(8.))
                    .font_family(data_font())
                    .text_size(px(10.5))
                    .text_color(t.text_muted)
                    .child(meta),
            )
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(7.))
                    .child(panel_button(
                        "home-ready-install",
                        "安装更新",
                        RailButtonKind::Solid,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.install_ready_plan(cx);
                        }),
                    ))
                    .child(panel_button(
                        "home-ready-later",
                        "稍后安装",
                        RailButtonKind::Line,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.plan_later(cx);
                        }),
                    )),
            )
            .child(panel_note(
                t,
                if predownload {
                    "安装前会先确认游戏已关闭；不会在进入游戏时强制安装，也不会自动应用预下载。"
                } else {
                    "安装前会先确认游戏已关闭。"
                },
            ))
    }
}
