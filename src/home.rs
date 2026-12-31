use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, ClickEvent, ElementId, FontWeight, Hsla, TimedTransformation, Transformation,
    div, px, rgba,
};

use crate::app::{LauncherView, LogTone, ProgressView, TIER_LABELS, data_font};
use crate::components::{glass, progress_meter};
use crate::icons::{AppIcon, icon};
use crate::motion;
use crate::theme::Palette;

const RAIL_WIDTH: f32 = 356.0;
const RAIL_PADDING_X: f32 = 19.0;
const RAIL_INNER_WIDTH: f32 = RAIL_WIDTH - RAIL_PADDING_X * 2.0;

#[derive(Clone, Copy)]
enum RailButtonKind {
    Solid,
    Line,
    Danger,
}

fn rail_panel(t: Palette, border: Hsla) -> gpui_kit::Div {
    div()
        .w_full()
        .pt(px(17.))
        .px(px(RAIL_PADDING_X))
        .pb(px(15.))
        .rounded(px(17.))
        .bg(t.panel)
        .border_1()
        .border_color(border)
        .shadow(vec![
            gpui_kit::BoxShadow::new(px(0.), px(24.), Hsla::from(rgba(0x000000F2)))
                .blur_radius(px(54.))
                .spread_radius(px(-28.)),
            gpui_kit::BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xEFF6F30F)))
                .blur_radius(px(0.))
                .inset(),
        ])
}

fn panel_heading() -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.))
}

fn panel_title(t: Palette) -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
}

fn panel_icon(kind: AppIcon, size: f32, color: Hsla, spin: bool, animate: bool) -> gpui_kit::Svg {
    let svg = icon(kind, size, color);
    if spin && animate {
        svg.with_timed_transformation(TimedTransformation::rotation(
            std::time::Duration::from_millis(900),
            Transformation::default(),
        ))
    } else {
        svg
    }
}

fn panel_note(t: Palette, text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div()
        .mt(px(11.))
        .pt(px(9.))
        .border_t_1()
        .border_color(t.border_soft)
        .text_size(px(11.5))
        .line_height(px(19.))
        .text_color(t.text_muted)
        .child(text.into())
}

fn panel_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    kind: RailButtonKind,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (bg, fg, border, hover_bg, hover_border) = match kind {
        RailButtonKind::Solid => (
            t.accent,
            t.on_accent,
            t.accent,
            t.accent_hover,
            t.accent_hover,
        ),
        RailButtonKind::Line => (
            Hsla::from(rgba(0x00000000)),
            t.text,
            t.border,
            t.accent.opacity(0.08),
            t.accent,
        ),
        RailButtonKind::Danger => (
            Hsla::from(rgba(0x00000000)),
            t.error,
            Hsla::from(rgba(0x00000000)),
            t.error.opacity(0.09),
            Hsla::from(rgba(0x00000000)),
        ),
    };
    let px_space = if matches!(kind, RailButtonKind::Danger) {
        7.0
    } else {
        13.0
    };
    div()
        .id(id)
        .h(px(33.))
        .px(px(px_space))
        .rounded(px(9.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .when(!disabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).border_color(hover_border))
                .on_click(on_click)
        })
        .when(disabled, |button| button.opacity(0.42))
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(label.into()),
        )
}

fn format_bytes(value: f64) -> String {
    if !value.is_finite() || value <= 0.0 {
        return "0 B".into();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut value = value;
    let mut index = 0;
    while value >= 1024.0 && index < units.len() - 1 {
        value /= 1024.0;
        index += 1;
    }
    if index == 0 {
        return format!("{} B", value.round() as u64);
    }
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{value:.digits$} {}", units[index])
}

fn format_speed(speed: f64) -> String {
    if !speed.is_finite() || speed < 1.0 {
        "0 B/s".into()
    } else {
        format!("{}/s", format_bytes(speed))
    }
}

fn format_eta(seconds: Option<f64>) -> String {
    let Some(seconds) = seconds.filter(|seconds| seconds.is_finite() && *seconds >= 0.0) else {
        return "计算中".into();
    };
    let total = seconds.ceil() as u64;
    if total < 60 {
        return format!("{total} 秒");
    }
    let minutes = total / 60;
    let rest = total % 60;
    if minutes < 60 {
        return format!("{minutes} 分 {rest:02} 秒");
    }
    let hours = minutes / 60;
    format!("{hours} 小时 {:02} 分", minutes % 60)
}

fn is_newer_version(candidate: &str, installed: &str) -> bool {
    let valid = |version: &str| {
        !version.is_empty()
            && version
                .split('.')
                .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
    };
    if !valid(candidate.trim()) || !valid(installed.trim()) {
        return false;
    }
    let left: Vec<u64> = candidate
        .trim()
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    let right: Vec<u64> = installed
        .trim()
        .split('.')
        .filter_map(|part| part.parse().ok())
        .collect();
    let count = left.len().max(right.len());
    for index in 0..count {
        let a = left.get(index).copied().unwrap_or(0);
        let b = right.get(index).copied().unwrap_or(0);
        if a != b {
            return a > b;
        }
    }
    false
}

impl LauncherView {
    pub(crate) fn render_home(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let home_progress = self.effective_progress();
        let show_logs = !self.logs.is_empty();
        let show_activity = show_logs || self.activity_engaged();
        let plan = &self.update_plan;
        let plan_ready = plan.available && plan.ready;
        let show_resume =
            home_progress.is_none() && self.pending_download.is_some() && self.resume_prompt_open;
        let uniform_blocked = self.incremental_busy.is_some()
            || self.game_job.is_some()
            || self.checkout_busy
            || self.tier_busy.is_some()
            || self.resume_busy
            || self.launching
            || self.stopping_game;
        let show_ready = home_progress.is_none()
            && !show_resume
            && plan_ready
            && self.plan_is_predownload()
            && !self.plan_dismissed
            && !uniform_blocked
            && !show_logs;

        let mut rail = div()
            .absolute()
            .left(px(24.))
            .bottom(px(24.))
            .w(px(RAIL_WIDTH))
            .flex()
            .flex_col()
            .gap(px(10.));

        if let Some(progress) = home_progress {
            rail = rail.child(self.render_home_progress(t, &progress, cx));
        } else if show_resume {
            rail = rail.child(self.render_home_resume(t, cx));
        } else if show_ready {
            rail = rail.child(self.render_home_ready(t, cx));
        } else {
            rail = rail.child(self.render_home_status(t, cx));
            if show_activity {
                rail = rail.child(self.render_home_activity(t, cx));
            }
        }

        div().size_full().relative().child(rail).child(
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
        let loading = status.is_none() && self.backend_error.is_none();
        let ok = status.is_some();
        let game_missing = !loading
            && self
                .setup
                .as_ref()
                .is_some_and(|setup| !setup.game_exe_exists);
        let check = self.update_check.as_ref();
        let version = if ok {
            status
                .and_then(|status| status.game_version.clone())
                .filter(|version| !version.trim().is_empty())
                .or_else(|| {
                    self.servers
                        .get(self.selected_server)
                        .map(|server| server.version.clone())
                })
                .unwrap_or_else(|| "—".into())
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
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
        let tier_text = if ok {
            format!("{tier_key} · {tier_name}")
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
        let latest_version = check.and_then(|check| check.game_latest_version.clone());
        let latest_known = latest_version
            .clone()
            .filter(|version| !version.trim().is_empty());
        let game_update_available = latest_known.as_deref().is_some_and(|latest| {
            is_newer_version(latest, &version)
                || check.is_some_and(|check| check.game_update_available)
        });
        let version_text = if ok {
            if game_update_available {
                if let Some(latest) = latest_known.as_deref() {
                    format!("{version}→{latest}")
                } else {
                    version.clone()
                }
            } else {
                version.clone()
            }
        } else {
            version.clone()
        };
        let current_server = status
            .and_then(|status| status.server.as_deref())
            .and_then(|key| self.servers.iter().find(|server| server.key == key))
            .map(|server| server.name)
            .unwrap_or("—");
        let selected_name = self
            .servers
            .get(self.selected_server)
            .map(|server| server.name)
            .unwrap_or("未选择服务器");
        let tool_update = status.is_some_and(|status| status.update_available)
            || check.is_some_and(|check| check.tool_update_available);
        let tool_version = status
            .and_then(|status| status.tool_version.clone())
            .filter(|version| !version.trim().is_empty());
        let tool_latest = status
            .and_then(|status| status.latest_tool_version.clone())
            .filter(|version| !version.trim().is_empty())
            .or_else(|| {
                check
                    .and_then(|check| check.latest_tool_version.clone())
                    .filter(|version| !version.trim().is_empty())
            });
        let tool_text = if ok {
            match (&tool_version, &tool_latest) {
                (Some(current), Some(latest)) if tool_update => format!("{current}→{latest}"),
                (Some(current), _) => current.clone(),
                (None, _) => "—".into(),
            }
        } else if loading {
            "读取中…".into()
        } else {
            "—".into()
        };
        let latest_text = if let Some(latest) = latest_known.as_deref() {
            latest.to_string()
        } else if self.update_check_busy {
            "检查中…".into()
        } else {
            "版本未知".into()
        };
        let latest_color = if game_update_available {
            t.gold
        } else if latest_known.is_some() {
            t.accent
        } else {
            t.text_muted
        };
        let disk = status
            .and_then(|status| status.disk_free_bytes)
            .map(format_bytes_u64)
            .unwrap_or_else(|| "—".into());
        let cache = status
            .and_then(|status| status.cache_bytes)
            .map(format_bytes_u64)
            .unwrap_or_else(|| "—".into());

        let note = if loading {
            "正在读取当前游戏、档位与工具状态…".to_string()
        } else if game_missing {
            "未检测到游戏本体：选择服务器与画质档位后点击「下载游戏」；Linux 上还需在「启动设置 → Linux 运行环境」安装 dwproton 与 Wine prefix。".to_string()
        } else if let Some(error) = self.backend_error.as_ref().filter(|_| !ok) {
            format!("状态读取失败：{error}")
        } else if !ok {
            "状态读取失败，请检查启动配置。".to_string()
        } else if self.launching {
            "启动游戏中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if self.stopping_game {
            "正在关闭游戏与相关后台进程…".to_string()
        } else if self.checkout_busy {
            let stage = self
                .checkout_target
                .as_deref()
                .and_then(|key| self.servers.iter().find(|server| server.key == key))
                .map(|server| format!("切换到{}", server.name))
                .unwrap_or_else(|| "切换服务器".into());
            format!("{stage}中… 若辅助工具长时间没有进展，会弹出启动保护提示。")
        } else if self.incremental_busy.is_some() {
            "处理游戏更新中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if let Some(tier) = &self.tier_busy {
            format!("处理{tier}画质档位中… 若辅助工具长时间没有进展，会弹出启动保护提示。")
        } else if self.game_job.is_some() {
            "处理中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if self.resume_busy {
            "继续下载中… 若辅助工具长时间没有进展，会弹出启动保护提示。".to_string()
        } else if selected_name != current_server {
            format!("已选择{selected_name}。按右下按钮切换后进入游戏；当前在航{current_server}。")
        } else if status.is_some_and(|status| !status.incomplete.is_empty()) {
            "当前档位的更新尚未完成，可在工具里运行「校验修复」。".to_string()
        } else if latest_known.is_none() && !self.update_check_busy {
            format!("一切就绪。三服官方最新版本暂不可用，不影响当前{current_server}启动。")
        } else {
            format!("一切就绪。当前{current_server}可直接进入游戏；也可先选择其他服务器。")
        };

        let refresh_spin = self.status_busy;
        let animate = !self.settings.reduce_motion;
        let refresh_disabled = self.status_busy;

        rail_panel(t, t.border_soft)
            .flex()
            .flex_col()
            .child(
                panel_heading()
                    .child(
                        panel_title(t)
                            .child(div().size(px(6.)).rounded_full().bg(t.accent))
                            .child("当前在航"),
                    )
                    .child(
                        div()
                            .id("home-status-refresh")
                            .h(px(26.))
                            .px(px(6.))
                            .rounded(px(7.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .when(!refresh_disabled, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.bg(t.accent.opacity(0.1)).text_color(t.accent)
                                    })
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.refresh_status(cx);
                                        this.check_updates(cx);
                                    }))
                            })
                            .when(refresh_disabled, |button| button.opacity(0.6))
                            .child(panel_icon(
                                AppIcon::Refresh,
                                13.,
                                t.text_muted,
                                refresh_spin,
                                animate,
                            ))
                            .child(div().text_size(px(11.5)).text_color(t.text_muted).child(
                                if refresh_spin {
                                    "刷新中…"
                                } else {
                                    "刷新"
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(data_font())
                            .text_size(px(36.))
                            .line_height(px(37.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if game_update_available {
                                t.gold
                            } else {
                                t.text
                            })
                            .child(version_text),
                    )
                    .child(
                        div()
                            .id("home-tier-menu")
                            .h(px(26.))
                            .px(px(9.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(if ok {
                                t.accent.opacity(0.28)
                            } else {
                                t.border_soft
                            })
                            .bg(t.accent.opacity(if ok { 0.06 } else { 0.0 }))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .when(ok, |button| {
                                button
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.bg(t.chip_hover).border_color(t.accent.opacity(0.7))
                                    })
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.tier_open = !this.tier_open;
                                        if this.tier_open && this.effective_path().is_some() {
                                            this.refresh_resources(cx);
                                        }
                                        cx.notify();
                                    }))
                            })
                            .child(
                                div()
                                    .font_family(data_font())
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.accent_hover)
                                    .child(tier_text.clone()),
                            )
                            .when(ok, |button| {
                                button.child(icon(AppIcon::ChevronDown, 12., t.accent_hover))
                            }),
                    ),
            )
            .child(
                div()
                    .mt(px(10.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(t.border_soft)
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(home_fact(
                        t,
                        "当前",
                        current_server.to_string(),
                        t.text_secondary,
                    ))
                    .child(
                        div()
                            .size(px(3.))
                            .rounded_full()
                            .bg(t.text_muted.opacity(0.65)),
                    )
                    .child(home_fact(
                        t,
                        "工具",
                        tool_text,
                        if tool_update && ok {
                            t.gold
                        } else {
                            t.text_secondary
                        },
                    ))
                    .child(
                        div()
                            .size(px(3.))
                            .rounded_full()
                            .bg(t.text_muted.opacity(0.65)),
                    )
                    .child(home_fact(t, "最新", latest_text, latest_color)),
            )
            .child(panel_note(t, note))
            .child(
                div()
                    .mt(px(9.))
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
                                    .font_family(data_font())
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
                                    .font_family(data_font())
                                    .text_size(px(10.5))
                                    .text_color(t.text_secondary)
                                    .child(cache),
                            ),
                    ),
            )
    }

    fn render_home_progress(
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

    fn render_home_resume(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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

    fn render_home_ready(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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

    fn render_home_activity(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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

fn home_fact(t: Palette, label: &'static str, value: String, color: Hsla) -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(label),
        )
        .child(
            div()
                .font_family(data_font())
                .text_size(px(11.))
                .text_color(color)
                .child(value),
        )
}

fn format_bytes_u64(bytes: u64) -> String {
    format_bytes(bytes as f64)
}
