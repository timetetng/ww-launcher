use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, ClickEvent, ClipboardItem, ElementId, FontWeight, Hsla, ObjectFit, Window, div,
    img, linear_color_stop, linear_gradient, px, rgba,
};

use crate::app::{
    DATA_FONT, LauncherView, Modal, Page, ProgressView, SANS, SettingsTab, TIER_LABELS, ToastKind,
    server_label,
};
use crate::components::{
    ButtonKind, button, card, hline, icon_button, icon_text_button, mono, section_title,
    segmented_option, small_button, soft_card, tag, toggle_switch, wave_progress,
};
use crate::icons::{AppIcon, icon};
use crate::model::{CleanTarget, format_bytes, settings_path};
use crate::motion;
use crate::theme::Palette;

const TIER_META: [(&str, &str, &str, &str); 3] = [
    ("SD", "标清", "流畅", "预计 26.4 GB"),
    ("HD", "高清", "均衡", "预计 42.8 GB"),
    ("UHD", "极致", "精细", "预计 68.2 GB"),
];

struct PageCopy {
    title: &'static str,
    subtitle: &'static str,
}

fn page_copy(page: Page) -> PageCopy {
    match page {
        Page::Home => PageCopy {
            title: "潮汐驾驶台",
            subtitle: "航行状态与快捷操作",
        },
        Page::Install => PageCopy {
            title: "安装引导",
            subtitle: "逐步完成 Linux 运行环境与画质资源部署",
        },
        Page::Clean => PageCopy {
            title: "残留清理",
            subtitle: "检查并释放下载缓存、旧补丁与残留文件",
        },
        Page::Settings => PageCopy {
            title: "设置",
            subtitle: "应用偏好与 ww-manager 配置",
        },
    }
}

impl LauncherView {
    fn render_nav(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let items = [
            (Page::Home, AppIcon::Home, "首页"),
            (Page::Install, AppIcon::Download, "安装"),
            (Page::Clean, AppIcon::Trash, "清理"),
            (Page::Settings, AppIcon::Settings, "设置"),
        ];
        div()
            .w(px(82.))
            .h_full()
            .bg(t.nav)
            .flex()
            .flex_col()
            .items_center()
            .pt(px(18.))
            .pb(px(16.))
            .gap(px(10.))
            .child(
                div()
                    .relative()
                    .size(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(AppIcon::Orbit, 44., t.accent).absolute().inset_0())
                    .child(icon(AppIcon::Star, 26., t.gold)),
            )
            .child(
                mono("WW", 12., t.text_secondary)
                    .flex()
                    .items_center()
                    .justify_center()
                    .w(px(34.))
                    .h(px(20.))
                    .rounded(px(7.))
                    .bg(t.primary_container),
            )
            .child(div().h(px(12.)))
            .children(items.into_iter().map(|(page, glyph, label)| {
                let active = self.page == page;
                div()
                    .id(("nav", page as usize))
                    .w(px(62.))
                    .py(px(8.))
                    .rounded(px(19.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .cursor_pointer()
                    .when(active, |item| item.bg(t.primary_container))
                    .when(!active, |item| item.hover(|style| style.bg(t.row_hover)))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.navigate(page, cx);
                    }))
                    .child(icon(
                        glyph,
                        20.,
                        if active {
                            t.on_primary_container
                        } else {
                            t.text_muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active {
                                t.on_primary_container
                            } else {
                                t.text_muted
                            })
                            .child(label),
                    )
            }))
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .size(px(8.))
                            .rounded_full()
                            .bg(if self.backend.is_some() {
                                t.success
                            } else {
                                t.error
                            }),
                    )
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(9.5))
                            .text_color(t.text_faint)
                            .child(if self.backend.is_some() {
                                "LINK"
                            } else {
                                "OFF"
                            }),
                    ),
            )
    }

    fn render_topbar(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let copy = page_copy(self.page);
        let wallpaper = &self.wallpapers[self.current];
        let total = self.wallpapers.len();
        let position = self.current + 1;
        let (badge_text, badge_ok) = self.backend_badge();
        let badge_color = if badge_ok { t.accent } else { t.error };

        div()
            .h(px(70.))
            .px(px(26.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_family(SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(copy.title),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.text_muted)
                            .child(copy.subtitle),
                    ),
            )
            .child(
                div()
                    .h(px(40.))
                    .px(px(6.))
                    .rounded_full()
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(2.))
                    .child(icon_button(
                        "wp-prev",
                        AppIcon::ChevronLeft,
                        15.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.step_wallpaper(-1);
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .px(px(4.))
                            .child(icon(AppIcon::Moon, 13., t.text_secondary))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(t.text_secondary)
                                    .child(format!("{} · {}", wallpaper.title, wallpaper.subtitle)),
                            )
                            .child(
                                div()
                                    .font_family(DATA_FONT)
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(format!("{position:02}/{total:02}")),
                            ),
                    )
                    .child(icon_button(
                        "wp-pause",
                        if self.paused {
                            AppIcon::Play
                        } else {
                            AppIcon::Pause
                        },
                        13.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.paused = !this.paused;
                            cx.notify();
                        }),
                    ))
                    .child(icon_button(
                        "wp-next",
                        AppIcon::ChevronRight,
                        15.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.step_wallpaper(1);
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .id("backend-badge")
                    .h(px(30.))
                    .px(px(12.))
                    .rounded_full()
                    .bg(t.panel)
                    .border_1()
                    .border_color(if badge_ok {
                        t.border
                    } else {
                        t.error.opacity(0.5)
                    })
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .when(!badge_ok, |badge| {
                        badge
                            .cursor_pointer()
                            .hover(|style| style.bg(t.chip_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.reconnect_backend(cx);
                            }))
                    })
                    .child(div().size(px(6.)).rounded_full().bg(badge_color))
                    .child(div().text_size(px(12.)).text_color(t.text_secondary).child(
                        if badge_ok {
                            badge_text
                        } else {
                            format!("{badge_text} · 点击重连")
                        },
                    )),
            )
            .child(
                div()
                    .h(px(34.))
                    .rounded(px(13.))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.border)
                    .flex()
                    .flex_row()
                    .items_center()
                    .px(px(2.))
                    .child(
                        div()
                            .id("win-min")
                            .h(px(28.))
                            .w(px(32.))
                            .rounded(px(10.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(t.chip_hover))
                            .on_click(|_: &ClickEvent, window, _| window.minimize_window())
                            .child(icon(AppIcon::Minus, 14., t.text_secondary)),
                    )
                    .child(
                        div()
                            .id("win-close")
                            .h(px(28.))
                            .w(px(32.))
                            .rounded(px(10.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgba(0x7B3631AA)))
                            .on_click(|_: &ClickEvent, window, _| window.remove_window())
                            .child(icon(AppIcon::Close, 14., t.text_secondary)),
                    ),
            )
    }

    fn backend_badge(&self) -> (String, bool) {
        if self.backend.is_none() {
            return ("后端未连接".into(), false);
        }
        if self.status_busy && self.status.is_none() {
            return ("正在连接 ww-manager…".into(), true);
        }
        if let Some(status) = &self.status {
            return (
                format!(
                    "ww-manager {}",
                    status.tool_version.as_deref().unwrap_or("?")
                ),
                true,
            );
        }
        if self.backend_error.is_some() {
            return ("后端状态异常".into(), false);
        }
        ("正在读取状态…".into(), true)
    }

    fn render_page(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.page {
            Page::Home => self.render_home(t, cx).into_any_element(),
            Page::Install => self.render_install(t, cx).into_any_element(),
            Page::Clean => self.render_clean(t, cx).into_any_element(),
            Page::Settings => self.render_settings(t, cx).into_any_element(),
        };
        div()
            .id("page-scroll")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .id(("page-content", self.page as usize))
                    .px(px(24.))
                    .pt(px(4.))
                    .pb(px(24.))
                    .with_animation(
                        ElementId::named_usize("page-anim", self.page as usize),
                        motion::spring_animation(),
                        |el, delta| {
                            el.opacity(motion::enter_alpha(delta))
                                .top(motion::enter_offset(delta, 10.0))
                        },
                    )
                    .child(content),
            )
    }

    fn render_footer(&self, t: Palette, _cx: &mut Context<Self>) -> impl IntoElement {
        let status_text = if let Some(progress) = &self.progress {
            progress.label.clone()
        } else if self.setup_running {
            "正在运行 setup_linux…".into()
        } else if let Some(error) = &self.backend_error {
            format!("后端错误：{error}")
        } else if let Some(log) = &self.last_log {
            log.clone()
        } else {
            "准备就绪 · ww-manager 作为唯一后端".into()
        };
        let show_progress = self.progress.is_some() || self.setup_running;
        div()
            .h(px(62.))
            .px(px(24.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(18.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("运行日志"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_family(DATA_FONT)
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(status_text),
                    ),
            )
            .when(show_progress, |footer| {
                let setup_progress = ProgressView {
                    label: "setup_linux".into(),
                    completed: 0.0,
                    total: None,
                };
                let shown = self
                    .progress
                    .as_ref()
                    .or_else(|| self.setup_running.then_some(&setup_progress));
                footer.child(
                    div()
                        .w(px(260.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(wave_progress(
                            t,
                            shown,
                            self.wave_phase,
                            self.wave_motion_allowed(),
                            true,
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .bg(if self.backend.is_some() {
                                t.success
                            } else {
                                t.error
                            }),
                    )
                    .child(div().text_size(px(11.5)).text_color(t.text_muted).child(
                        if self.backend.is_some() {
                            "ww-manager 已连接"
                        } else {
                            "ww-manager 未连接"
                        },
                    )),
            )
    }

    fn render_home(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .gap(px(18.))
            .items_start()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(self.render_hero(t, cx))
                    .child(self.render_servers(t, cx))
                    .child(self.render_quick_actions(t, cx))
                    .child(self.render_update_card(t, cx)),
            )
            .child(
                div()
                    .w(px(340.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(self.render_launch_card(t, cx))
                    .child(self.render_details_card(t, cx))
                    .child(self.render_log_card(t, cx)),
            )
    }

    fn render_hero(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.as_ref();
        let server_key = status.and_then(|s| s.server.as_deref());
        let active_server = server_label(server_key);
        let version = status
            .and_then(|s| s.game_version.clone())
            .or_else(|| {
                self.servers
                    .get(self.selected_server)
                    .map(|s| s.version.clone())
                    .filter(|v| v != "—")
            })
            .unwrap_or_else(|| "—".into());
        let active_tier = status
            .and_then(|s| s.active_tier.clone())
            .unwrap_or_else(|| {
                TIER_META
                    .get(self.tier_index)
                    .map(|(key, _, _, _)| (*key).to_string())
                    .unwrap_or_else(|| "未安装".into())
            });
        let tier_feel = TIER_META
            .iter()
            .find(|(key, _, _, _)| key.eq_ignore_ascii_case(&active_tier))
            .map(|(_, _, feel, _)| *feel)
            .unwrap_or("未选择");
        let game_dir = status
            .and_then(|s| s.game_dir.clone())
            .or_else(|| self.effective_path().map(|p| p.display().to_string()))
            .unwrap_or_else(|| "尚未设置游戏目录".into());
        let summary = self.status_summary();
        let show_progress = self.progress.is_some() || self.setup_running;
        let setup_progress = ProgressView {
            label: "setup_linux · 安装 Linux 运行环境".into(),
            completed: 0.0,
            total: None,
        };
        let shown_progress = self
            .progress
            .as_ref()
            .or_else(|| self.setup_running.then_some(&setup_progress));
        let not_installed = status.is_none();

        card(t)
            .p(px(22.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(icon(AppIcon::Server, 15., t.text_muted))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_muted)
                            .child(format!("当前区域 · {active_server}")),
                    )
                    .child(if status.is_some() {
                        tag(t, "在航", t.accent).into_any_element()
                    } else {
                        tag(t, "未连接", t.error).into_any_element()
                    })
                    .child(div().flex_1())
                    .child(icon_button(
                        "hero-refresh",
                        AppIcon::Refresh,
                        15.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_status(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(16.))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(64.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(64.))
                            .text_color(t.text)
                            .child(version),
                    )
                    .child(
                        div()
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .id("tier-badge")
                                    .h(px(34.))
                                    .px(px(12.))
                                    .rounded_full()
                                    .bg(t.selected)
                                    .border_1()
                                    .border_color(t.selected_border)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.chip_hover))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.tier_open = !this.tier_open;
                                        if this.tier_open
                                            && this.resources.is_none()
                                            && this.effective_path().is_some()
                                        {
                                            this.refresh_resources(cx);
                                        }
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.accent)
                                            .child(format!("{active_tier} · {tier_feel}")),
                                    )
                                    .child(icon(AppIcon::ChevronDown, 13., t.accent)),
                            )
                            .child(div().text_size(px(11.5)).text_color(t.text_faint).child(
                                if not_installed {
                                    "尚未连接或未安装"
                                } else {
                                    "点击切换画质档位"
                                },
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(AppIcon::Folder, 13., t.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(DATA_FONT)
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(game_dir),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(19.))
                    .text_color(t.text_secondary)
                    .child(summary),
            )
            .child(
                div()
                    .rounded(px(16.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(t.border_soft)
                    .px(px(16.))
                    .py(px(12.))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child(if show_progress {
                                "传输进度 · 实时波形"
                            } else {
                                "空闲 · 等待下一次航行"
                            }),
                    )
                    .child(wave_progress(
                        t,
                        shown_progress,
                        self.wave_phase,
                        self.wave_motion_allowed(),
                        false,
                    )),
            )
    }

    fn status_summary(&self) -> String {
        let mut parts = Vec::new();
        if let Some(status) = &self.status {
            match &status.game_dir {
                Some(dir) => parts.push(format!("游戏目录 {dir}")),
                None => parts.push("未设置游戏目录".into()),
            }
            if let Some(free) = status.disk_free_bytes {
                parts.push(format!("磁盘可用 {}", format_bytes(free)));
            }
            if let Some(cache) = status.cache_bytes {
                parts.push(format!("缓存占用 {}", format_bytes(cache)));
            }
            if !status.incomplete.is_empty() {
                parts.push(format!("{} 个资源包未完成", status.incomplete.len()));
            }
            if status.update_available {
                if let Some(latest) = &status.latest_tool_version {
                    parts.push(format!("ww-manager 可更新至 {latest}"));
                } else {
                    parts.push("ww-manager 有可用更新".into());
                }
            }
        } else if let Some(error) = &self.backend_error {
            parts.push(format!("后端错误：{error}"));
        } else {
            parts.push("正在读取 ww-manager 状态…".into());
        }
        parts.join(" · ")
    }

    fn render_servers(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let active_index = self
            .status
            .as_ref()
            .and_then(|status| status.server.as_deref())
            .and_then(|key| self.servers.iter().position(|server| server.key == key));
        card(t)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(icon_text_button(
                        "refresh-status-btn",
                        "刷新状态",
                        AppIcon::Refresh,
                        ButtonKind::Text,
                        t,
                        self.status_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_status(cx)),
                    ))
                    .child(div().text_size(px(11.5)).text_color(t.text_faint).child(
                        if self.checkout_busy {
                            "正在切换服务器…"
                        } else {
                            "点击服务器卡片切换区域"
                        },
                    )),
            )
            .child(div().flex().flex_row().gap(px(10.)).children(
                self.servers.iter().enumerate().map(|(index, server)| {
                    let selected = index == self.selected_server;
                    let is_active = active_index == Some(index);
                    let version = server.version.clone();
                    div()
                        .id(("server", index))
                        .flex_1()
                        .min_w(px(0.))
                        .rounded(px(18.))
                        .border_1()
                        .border_color(if selected {
                            t.selected_border
                        } else {
                            t.border_soft
                        })
                        .when(selected, |card| card.bg(t.selected))
                        .when(!selected, |card| card.bg(t.surface_dim))
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover(move |style| {
                            style.bg(if selected { t.selected } else { t.row_hover })
                        })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.select_server(index, cx);
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(7.))
                                .child(div().size(px(7.)).rounded_full().bg(server.color))
                                .child(
                                    div()
                                        .text_size(px(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(server.name),
                                )
                                .when(is_active, |row| {
                                    row.child(
                                        div().text_size(px(10.)).text_color(t.accent).child("当前"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .font_family(DATA_FONT)
                                .text_size(px(11.5))
                                .text_color(t.text_secondary)
                                .child(format!("版本 {version}")),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(if selected || is_active {
                                    t.accent
                                } else {
                                    t.text_faint
                                })
                                .child(if is_active {
                                    "当前在航"
                                } else if selected {
                                    "点击确认切换"
                                } else {
                                    "点击选择"
                                }),
                        )
                }),
            ))
    }

    fn render_quick_actions(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        card(t)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_muted)
                    .child("快捷入口"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.))
                    .child(
                        div()
                            .id("quick-log")
                            .flex_1()
                            .h(px(64.))
                            .rounded(px(16.))
                            .bg(t.surface_dim)
                            .border_1()
                            .border_color(t.border_soft)
                            .px(px(14.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.row_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_log(cx);
                            }))
                            .child(
                                div()
                                    .size(px(34.))
                                    .rounded_full()
                                    .bg(t.primary_container)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(
                                        if self.log_busy {
                                            AppIcon::Refresh
                                        } else {
                                            AppIcon::FileText
                                        },
                                        16.,
                                        t.on_primary_container,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("查看抽卡记录链接"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("读取 game.log 解析出的链接"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("quick-install")
                            .flex_1()
                            .h(px(64.))
                            .rounded(px(16.))
                            .bg(t.surface_dim)
                            .border_1()
                            .border_color(t.border_soft)
                            .px(px(14.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .cursor_pointer()
                            .hover(|s| s.bg(t.row_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.navigate(Page::Install, cx);
                            }))
                            .child(
                                div()
                                    .size(px(34.))
                                    .rounded_full()
                                    .bg(t.secondary_container)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(AppIcon::Terminal, 16., t.on_primary_container)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("Linux 安装引导"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("setup_linux 与 run_ww"),
                                    ),
                            ),
                    ),
            )
    }

    fn render_launch_card(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let server = &self.servers[self.selected_server];
        let version = server.version.clone();
        let tier_key = self
            .status
            .as_ref()
            .and_then(|s| s.active_tier.clone())
            .or_else(|| {
                TIER_META
                    .get(self.tier_index)
                    .map(|(key, _, _, _)| (*key).to_string())
            })
            .unwrap_or_else(|| "SD".into());
        let can_launch = self.backend.is_some() && !self.launching;
        card(t)
            .bg(t.primary_container)
            .border_color(t.selected_border)
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.on_primary_container)
                            .child("准备启航"),
                    )
                    .child(icon(AppIcon::Star, 18., t.gold)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(12.))
                            .text_color(t.on_primary_container.opacity(0.72))
                            .child(format!("{} · {version} · {tier_key}", server.name)),
                    )
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(if self.launching {
                                "正在启动…"
                            } else {
                                "进入游戏"
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.on_primary_container.opacity(0.8))
                            .child("经由 run_ww 启动，缺失时会引导安装"),
                    ),
            )
            .child(
                button(
                    "launch-button",
                    if self.launching {
                        "正在启动游戏…"
                    } else {
                        "通过 run_ww 启动"
                    },
                    ButtonKind::Filled,
                    t,
                    !can_launch,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.launch_game(cx);
                    }),
                )
                .w_full(),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.))
                    .child(
                        small_button(
                            "open-install",
                            "安装引导",
                            ButtonKind::Tonal,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.navigate(Page::Install, cx);
                            }),
                        )
                        .flex_1(),
                    )
                    .child(
                        small_button(
                            "open-clean",
                            "清理缓存",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.navigate(Page::Clean, cx);
                            }),
                        )
                        .flex_1(),
                    ),
            )
    }

    fn render_details_card(&self, t: Palette, _cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.as_ref();
        let tool_version = status
            .and_then(|s| s.tool_version.clone())
            .unwrap_or_else(|| "—".into());
        let latest = status
            .and_then(|s| s.latest_tool_version.clone())
            .unwrap_or_else(|| "—".into());
        let disk = status
            .and_then(|s| s.disk_free_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        let cache = status
            .and_then(|s| s.cache_bytes)
            .map(format_bytes)
            .unwrap_or_else(|| "—".into());
        let update = status.is_some_and(|s| s.update_available);
        card(t)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(t.text_muted)
                    .child("航行数据"),
            )
            .child(self.detail_row(
                t,
                AppIcon::ToolSliders,
                "ww-manager",
                tool_version,
                if update { t.accent } else { t.text_secondary },
            ))
            .child(self.detail_row(t, AppIcon::Refresh, "最新版本", latest, t.accent))
            .child(self.detail_row(t, AppIcon::HardDrive, "磁盘可用", disk, t.success))
            .child(self.detail_row(t, AppIcon::Package, "缓存占用", cache, t.gold))
            .child(hline(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.5))
                            .text_color(t.text_faint)
                            .child("配置路径"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(DATA_FONT)
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(settings_path().display().to_string()),
                    ),
            )
    }

    fn detail_row(
        &self,
        t: Palette,
        glyph: AppIcon,
        label: &'static str,
        value: String,
        value_color: Hsla,
    ) -> impl IntoElement {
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
                    .gap(px(8.))
                    .child(icon(glyph, 14., t.text_muted))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_secondary)
                            .child(label),
                    ),
            )
            .child(
                div()
                    .font_family(DATA_FONT)
                    .text_size(px(12.))
                    .text_color(value_color)
                    .child(value),
            )
    }

    fn render_log_card(&self, t: Palette, _cx: &mut Context<Self>) -> impl IntoElement {
        let line = self
            .progress
            .as_ref()
            .map(|p| p.label.clone())
            .or_else(|| self.last_log.clone())
            .or_else(|| self.backend_error.clone())
            .unwrap_or_else(|| "尚无事件".into());
        card(t)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(AppIcon::Terminal, 14., t.text_muted))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.text_muted)
                            .child("最近事件"),
                    ),
            )
            .child(
                div()
                    .font_family(DATA_FONT)
                    .text_size(px(11.))
                    .line_height(px(17.))
                    .text_color(t.text_secondary)
                    .child(line),
            )
    }

    fn render_install(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let setup = self.setup.as_ref();
        let script_ok = setup.is_some_and(|s| s.script_exists);
        let run_ww_ok = setup.is_some_and(|s| s.run_ww_exists);
        let game_ok = setup.is_some_and(|s| s.game_exists);
        let script_path = setup
            .and_then(|s| s.script.clone())
            .unwrap_or_else(|| "通过 ww-manager 查询".into());
        let run_ww_path = setup
            .and_then(|s| s.run_ww.clone())
            .unwrap_or_else(|| "尚未安装".into());
        let game_dir = self
            .effective_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.))
                    .items_start()
                    .child(
                        card(t)
                            .flex_1()
                            .min_w(px(0.))
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                "运行环境检查",
                                "standalone install guide · 使用 ww-manager setup_linux",
                            ))
                            .child(self.check_row(t, "安装脚本 setup-linux.sh", &script_path, script_ok, setup.is_some()))
                            .child(self.check_row(t, "run_ww 启动器", &run_ww_path, run_ww_ok, setup.is_some()))
                            .child(self.check_row(t, "游戏目录", &game_dir, game_ok, self.effective_path().is_some()))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        icon_text_button(
                                            "setup-recheck",
                                            "重新检查",
                                            AppIcon::Refresh,
                                            ButtonKind::Tonal,
                                            t,
                                            self.setup_busy,
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.refresh_setup(cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        small_button(
                                            "setup-edit-dir",
                                            "修改游戏目录",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                                this.open_game_dir_editor(window, cx);
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        card(t)
                            .w(px(330.))
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                "一键安装",
                                "执行 ww-manager 的 setup_linux action=run",
                            ))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .line_height(px(20.))
                                    .text_color(t.text_secondary)
                                    .child("检查并安装 Wine/Proton、run_ww 等运行环境。脚本可能会修改用户目录下的配置，执行前会再次确认。"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div().flex().child(icon_text_button(
                                            "setup-run",
                                            if self.setup_running {
                                                "正在安装…"
                                            } else {
                                                "安装运行环境"
                                            },
                                            if self.setup_running {
                                                AppIcon::Refresh
                                            } else {
                                                AppIcon::Terminal
                                            },
                                            ButtonKind::Filled,
                                            t,
                                            self.setup_running || self.backend.is_none(),
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.ask_setup_run(cx);
                                            }),
                                        )),
                                    ),
                            )
                            .when(self.setup_running, |panel| {
                                panel.child(wave_progress(
                                    t,
                                    self.progress.as_ref(),
                                    self.wave_phase,
                                    self.wave_motion_allowed(),
                                    true,
                                ))
                            })
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child(if run_ww_ok && game_ok {
                                        "环境已就绪，可以直接启动游戏。"
                                    } else {
                                        "完成后回到首页点击「进入游戏」。"
                                    }),
                            ),
                    ),
            )
            .child(self.render_resources(t, cx))
            .child(self.render_game_card(t, cx))
    }

    fn render_update_card(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.status.as_ref();
        let has_path = self.effective_path().is_some();
        let busy = self.incremental_busy.is_some()
            || self.tool_updating
            || self.game_job.is_some()
            || self.backend.is_none();
        let update_available = status.is_some_and(|s| s.update_available);
        let latest_tool = status
            .and_then(|s| s.latest_tool_version.clone())
            .unwrap_or_default();
        let schedule_rows = [
            ("下一版本", status.and_then(|s| s.schedule_target.clone())),
            (
                "预下载",
                status.and_then(|s| s.schedule_predownload.clone()),
            ),
            (
                "维护时间",
                status.and_then(|s| s.schedule_maintenance.clone()),
            ),
        ];
        let incremental_label = self
            .incremental_busy
            .as_deref()
            .map(|action| {
                if action == "apply" {
                    "正在应用增量更新…"
                } else {
                    "正在预下载更新包…"
                }
            })
            .or(self.game_job.as_deref())
            .or(self.tool_updating.then_some("正在更新 ww-manager…"));
        card(t)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(section_title(
                t,
                "更新与维护",
                "游戏增量更新、文件校验与 ww-manager 更新",
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(7.))
                    .when(
                        schedule_rows.iter().all(|(_, value)| value.is_none()),
                        |panel| {
                            panel.child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child("暂未获取到版本日程提示，可直接预下载或校验当前版本。"),
                            )
                        },
                    )
                    .children(schedule_rows.into_iter().filter_map(|(label, value)| {
                        let value = value?;
                        Some(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(t.text_muted)
                                        .child(label),
                                )
                                .child(
                                    div()
                                        .font_family(DATA_FONT)
                                        .text_size(px(11.5))
                                        .text_color(t.text_secondary)
                                        .child(value),
                                ),
                        )
                    })),
            )
            .when_some(incremental_label, |panel, label| {
                panel.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.accent)
                        .child(label.to_string()),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(small_button(
                        "inc-download",
                        "预下载更新包",
                        ButtonKind::Tonal,
                        t,
                        busy || !has_path,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.ask_incremental("download", cx);
                        }),
                    ))
                    .child(small_button(
                        "inc-apply",
                        "应用增量更新",
                        ButtonKind::Outline,
                        t,
                        busy || !has_path,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.ask_incremental("apply", cx);
                        }),
                    ))
                    .child(small_button(
                        "verify-new",
                        "校验新版本",
                        ButtonKind::Outline,
                        t,
                        busy || !has_path,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_sync(true, false, cx);
                        }),
                    )),
            )
            .when(update_available, |panel| {
                panel.child(hline(t)).child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.text)
                                        .child(if latest_tool.is_empty() {
                                            "发现 ww-manager 新版本".to_string()
                                        } else {
                                            format!("ww-manager 可更新至 {latest_tool}")
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(t.text_muted)
                                        .child("更新完成后会自动重连后端"),
                                ),
                        )
                        .child(small_button(
                            "tool-update",
                            if self.tool_updating {
                                "更新中…"
                            } else {
                                "更新 ww-manager"
                            },
                            ButtonKind::Filled,
                            t,
                            busy,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.ask_update_tool(cx);
                            }),
                        )),
                )
            })
    }

    fn render_game_card(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let setup = self.setup.as_ref();
        let game_exists = setup.is_some_and(|s| s.game_exists);
        let game_dir = setup
            .and_then(|s| s.game_dir.clone())
            .or_else(|| self.effective_path().map(|p| p.display().to_string()))
            .unwrap_or_else(|| "尚未设置游戏目录".into());
        let busy =
            self.game_job.is_some() || self.backend.is_none() || self.effective_path().is_none();
        let server_buttons = self.servers.iter().enumerate().map(|(index, server)| {
            segmented_option(
                "dl-server",
                server.name,
                self.download_server == index,
                t,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.download_server = index;
                    cx.notify();
                }),
            )
        });
        let tier_buttons = TIER_LABELS
            .iter()
            .enumerate()
            .map(|(index, (key, name, _))| {
                segmented_option(
                    "dl-tier",
                    format!("{key} {name}"),
                    self.download_tier == index,
                    t,
                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.download_tier = index;
                        cx.notify();
                    }),
                )
            });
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
                        "游戏本体",
                        "通过 ww-manager download / sync 安装与校验",
                    ))
                    .child(if game_exists {
                        tag(t, "已检测到游戏", t.success)
                    } else {
                        tag(t, "未检测到游戏", t.gold)
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(AppIcon::Folder, 13., t.text_muted))
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(game_dir),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(20.))
                    .text_color(t.text_secondary)
                    .child(if game_exists {
                        "可下载缺失资源、校验并修复损坏文件，或在版本更新后校验新版本。"
                    } else {
                        "本地尚未检测到完整游戏。选择服务器与初始画质档位后，通过 ww-manager 下载游戏本体和资源包。"
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child("服务器"),
                            )
                            .children(server_buttons),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child("画质"),
                            )
                            .children(tier_buttons),
                    ),
            )
            .when_some(self.game_job.clone(), |panel, label| {
                panel
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.accent)
                            .child(label),
                    )
                    .child(wave_progress(
                        t,
                        self.progress.as_ref(),
                        self.wave_phase,
                        self.wave_motion_allowed(),
                        true,
                    ))
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(icon_text_button(
                        "game-download",
                        if self.game_job.is_some() {
                            "处理中…"
                        } else {
                            "下载并安装游戏"
                        },
                        AppIcon::Download,
                        ButtonKind::Filled,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.ask_download_game(cx);
                        }),
                    ))
                    .child(small_button(
                        "game-sync",
                        "校验并修复文件",
                        ButtonKind::Tonal,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_sync(false, false, cx);
                        }),
                    ))
                    .child(small_button(
                        "game-rehash",
                        "强制重新校验",
                        ButtonKind::Outline,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_sync(false, true, cx);
                        }),
                    )),
            )
    }

    fn check_row(
        &self,
        t: Palette,
        label: &'static str,
        value: &str,
        ok: bool,
        known: bool,
    ) -> impl IntoElement {
        soft_card(t)
            .px(px(14.))
            .py(px(10.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .size(px(24.))
                    .rounded_full()
                    .bg(if !known {
                        t.secondary_container
                    } else if ok {
                        t.success.opacity(0.2)
                    } else {
                        t.error_container
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        if !known {
                            AppIcon::Info
                        } else if ok {
                            AppIcon::Check
                        } else {
                            AppIcon::Warning
                        },
                        13.,
                        if known && ok {
                            t.success
                        } else if known {
                            t.error
                        } else {
                            t.text_muted
                        },
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(label),
                    )
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(value.to_string()),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(if known && ok { t.success } else { t.text_faint })
                    .child(if !known {
                        "等待检查"
                    } else if ok {
                        "就绪"
                    } else {
                        "缺失"
                    }),
            )
    }

    fn render_resources(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<(String, String, bool, bool)> = TIER_META
            .iter()
            .map(|(key, _, _, _)| {
                let row = self.resources.as_ref().and_then(|resources| {
                    resources
                        .iter()
                        .find(|row| row.tier.eq_ignore_ascii_case(key))
                });
                match row {
                    Some(row) => (
                        row.tier.clone(),
                        row.state_label().to_string(),
                        row.present,
                        row.active,
                    ),
                    None if self.resources.is_some() => {
                        ((*key).to_string(), "未安装".to_string(), false, false)
                    }
                    None => ((*key).to_string(), "未读取".to_string(), false, false),
                }
            })
            .collect();
        let has_path = self.effective_path().is_some();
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
                        "画质资源包",
                        "resource list / install / use / remove",
                    ))
                    .child(small_button(
                        "resources-refresh",
                        "刷新资源",
                        ButtonKind::Outline,
                        t,
                        self.resources_busy || !has_path,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.refresh_resources(cx);
                        }),
                    )),
            )
            .when(!has_path, |panel| {
                panel.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.text_muted)
                        .child("请先在上方或设置中设置游戏目录，再读取画质资源。"),
                )
            })
            .children(rows.into_iter().enumerate().map(
                |(index, (tier, state, present, active))| {
                    let meta = TIER_META
                        .get(index)
                        .copied()
                        .unwrap_or(("?", "画质", "", ""));
                    let _ = present;
                    self.resource_row(t, tier, state, meta, active, cx)
                },
            ))
    }

    fn resource_row(
        &self,
        t: Palette,
        tier: String,
        state: String,
        meta: (&str, &str, &str, &str),
        active: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let tier = tier.as_str();
        let state = state.as_str();
        let (key, name, feel, size) = meta;
        let works = self.tier_busy.as_deref() == Some(tier);
        let busy = self.tier_busy.is_some();
        let installed = state == "已安装";
        let state_color = if active {
            t.accent
        } else if installed {
            t.success
        } else if state == "未读取" {
            t.text_faint
        } else {
            t.gold
        };
        let tier_owned = tier.to_string();
        soft_card(t)
            .px(px(16.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(52.))
                            .h(px(52.))
                            .rounded(px(16.))
                            .bg(if active {
                                t.selected
                            } else {
                                t.secondary_container
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .font_family(DATA_FONT)
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if active { t.accent } else { t.text_secondary })
                                    .child(key.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(format!("{name} · {feel}")),
                                    )
                                    .child(tag(t, state.to_string(), state_color))
                                    .when(active, |row| row.child(tag(t, "使用中", t.accent))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child(format!("{size} · 画质资源 {tier}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .when(works, |actions| {
                                actions.child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.accent)
                                        .child("处理中…"),
                                )
                            })
                            .when(!works && !installed, |actions| {
                                let install_label = match state {
                                    "未完成" => "继续安装",
                                    "待校验" => "校验并修复",
                                    _ => "下载并安装",
                                };
                                actions.child(small_button(
                                    format!("tier-install-{tier}"),
                                    install_label,
                                    ButtonKind::Tonal,
                                    t,
                                    busy || self.effective_path().is_none(),
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.ask_install_tier(&tier_owned, cx);
                                    }),
                                ))
                            })
                            .when(!works && installed && !active, |actions| {
                                let use_tier = tier.to_string();
                                let remove_tier = tier.to_string();
                                actions
                                    .child(small_button(
                                        format!("tier-use-{tier}"),
                                        "切换到该档位",
                                        ButtonKind::Filled,
                                        t,
                                        busy || self.effective_path().is_none(),
                                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.use_tier(&use_tier, cx);
                                        }),
                                    ))
                                    .child(small_button(
                                        format!("tier-remove-{tier}"),
                                        "移除",
                                        ButtonKind::Danger,
                                        t,
                                        busy,
                                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.ask_remove_tier(&remove_tier, cx);
                                        }),
                                    ))
                            }),
                    ),
            )
    }

    fn render_clean(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(categories) = &self.clean_categories else {
            return div().flex().flex_col().gap(px(16.)).child(
                card(t)
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(t, "残留清理", "读取 ww-manager clean list"))
                    .child(div().text_size(px(13.)).text_color(t.text_muted).child(
                        if self.clean_busy {
                            "正在读取可清理项目…"
                        } else if self.effective_path().is_none() {
                            "请先设置游戏目录，再查看可清理内容。"
                        } else {
                            "暂无可展示的清理项，点击刷新重试。"
                        },
                    ))
                    .child(div().flex().child(icon_text_button(
                        "clean-refresh",
                        if self.clean_busy {
                            "读取中…"
                        } else {
                            "读取清理项"
                        },
                        AppIcon::Refresh,
                        ButtonKind::Tonal,
                        t,
                        self.clean_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.refresh_clean(cx)),
                    ))),
            );
        };
        let selected_count = categories
            .iter()
            .flat_map(|category| category.targets.iter())
            .filter(|target| self.selected_clean.contains(&target.key))
            .count();
        let selected_bytes: u64 = categories
            .iter()
            .flat_map(|category| category.targets.iter())
            .filter(|target| self.selected_clean.contains(&target.key))
            .map(|target| target.usage.exclusive)
            .sum();

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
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
                                "清理概览",
                                "清理选定缓存与残留；卸载游戏本体将在确认框中单独警告",
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(icon_text_button(
                                        "clean-refresh",
                                        "刷新",
                                        AppIcon::Refresh,
                                        ButtonKind::Outline,
                                        t,
                                        self.clean_busy,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.refresh_clean(cx)
                                        }),
                                    ))
                                    .child(button(
                                        "clean-delete",
                                        if self.clean_busy {
                                            "处理中…"
                                        } else {
                                            "清理所选"
                                        },
                                        ButtonKind::Danger,
                                        t,
                                        self.clean_busy || selected_count == 0,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.ask_clean_selected(cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(18.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.text_muted)
                                    .child(format!("已选 {selected_count} 项")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.text_muted)
                                    .child(format!("预计释放 {}", format_bytes(selected_bytes))),
                            ),
                    ),
            )
            .children(categories.iter().map(|category| {
                card(t)
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(category.label.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child(category.description.clone()),
                            ),
                    )
                    .when(category.targets.is_empty(), |body| {
                        body.child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.text_faint)
                                .child("该分类下没有可清理项目。"),
                        )
                    })
                    .children(
                        category
                            .targets
                            .iter()
                            .map(|target| self.clean_target_row(t, target, cx)),
                    )
            }))
    }

    fn clean_target_row(
        &self,
        t: Palette,
        target: &CleanTarget,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let selectable = !target.empty && target.blocked.is_none();
        let selected = self.selected_clean.contains(&target.key);
        let key = target.key.clone();
        let detail = if target.detail.is_empty() {
            format!(
                "逻辑占用 {} · 可释放 {}",
                format_bytes(target.usage.logical),
                format_bytes(target.usage.exclusive)
            )
        } else {
            target.detail.clone()
        };
        soft_card(t)
            .px(px(14.))
            .py(px(11.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .when(!selectable, |row| row.opacity(0.55))
            .child(
                div()
                    .id(format!("clean-check-{}", target.key))
                    .size(px(22.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border })
                    .bg(if selected {
                        t.accent
                    } else {
                        Hsla::from(rgba(0x00000000))
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(selectable, |checkbox| {
                        checkbox.cursor_pointer().on_click(cx.listener(
                            move |this, _: &ClickEvent, _, cx| {
                                if let Some(index) =
                                    this.selected_clean.iter().position(|item| item == &key)
                                {
                                    this.selected_clean.remove(index);
                                } else {
                                    this.selected_clean.push(key.clone());
                                }
                                cx.notify();
                            },
                        ))
                    })
                    .when(selected, |checkbox| {
                        checkbox.child(icon(AppIcon::Check, 14., t.on_accent))
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(target.label.clone()),
                            )
                            .when(target.active, |row| row.child(tag(t, "使用中", t.accent)))
                            .when(target.cleanup == "uninstall", |row| {
                                row.child(tag(t, "会卸载游戏本体", t.error))
                            })
                            .when_some(target.blocked.clone(), |row, reason| {
                                row.child(tag(t, reason, t.error))
                            })
                            .when(target.empty, |row| {
                                row.child(tag(t, "无缓存", t.text_faint))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(detail),
                    )
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child(target.key.clone()),
                    ),
            )
    }

    fn render_settings(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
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
                            .gap(px(8.))
                            .child(div().size(px(7.)).rounded_full().bg(t.accent))
                            .child(
                                div().text_size(px(12.5)).text_color(t.text_muted).child(
                                    "设置会立即应用到启动器，ww-manager 配置通过协议实时读写",
                                ),
                            ),
                    )
                    .child(
                        div()
                            .h(px(40.))
                            .px(px(4.))
                            .rounded_full()
                            .bg(t.panel)
                            .border_1()
                            .border_color(t.border)
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.))
                            .child(segmented_option(
                                "tab-app",
                                "应用设置",
                                self.settings_tab == SettingsTab::App,
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings_tab = SettingsTab::App;
                                    cx.notify();
                                }),
                            ))
                            .child(segmented_option(
                                "tab-config",
                                "ww-manager 配置",
                                self.settings_tab == SettingsTab::Config,
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings_tab = SettingsTab::Config;
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(match self.settings_tab {
                SettingsTab::App => self.render_app_settings(t, cx).into_any_element(),
                SettingsTab::Config => self.render_ww_config(t, cx).into_any_element(),
            })
    }

    fn render_app_settings(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let game_dir = self
            .effective_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());
        let config_file = settings_path().display().to_string();
        let rotate_options = [10u64, 15, 30, 60];
        div()
            .flex()
            .flex_row()
            .gap(px(16.))
            .items_start()
            .child(
                card(t)
                    .flex_1()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(section_title(
                        t,
                        "启动与游戏目录",
                        "应用设置保存在本地 JSON，不会同步到云端",
                    ))
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child("游戏目录"),
                            )
                            .child(
                                div()
                                    .font_family(DATA_FONT)
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(game_dir),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(8.))
                                    .child(small_button(
                                        "edit-game-dir",
                                        "选择游戏目录",
                                        ButtonKind::Tonal,
                                        t,
                                        false,
                                        cx.listener(|this, _: &ClickEvent, window, cx| {
                                            this.open_game_dir_editor(window, cx);
                                        }),
                                    ))
                                    .child(small_button(
                                        "open-install-from-settings",
                                        "打开安装引导",
                                        ButtonKind::Outline,
                                        t,
                                        false,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.navigate(Page::Install, cx);
                                        }),
                                    ))
                                    .when(self.effective_path().is_some(), |row| {
                                        row.child(small_button(
                                            "open-game-dir",
                                            "打开目录",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.open_game_dir(cx);
                                            }),
                                        ))
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("启动时打开"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child("启动器打开后默认停留的页面"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(segmented_option(
                                        "start-home",
                                        "首页",
                                        self.settings.start_page == "home",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.start_page = "home".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    ))
                                    .child(segmented_option(
                                        "start-install",
                                        "安装引导",
                                        self.settings.start_page == "install",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.start_page = "install".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("自动轮换壁纸"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child("空闲时按固定间隔切换，并同步提取主题配色"),
                                    ),
                            )
                            .child(toggle_switch(
                                "toggle-rotate",
                                self.settings.auto_rotate,
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.auto_rotate = !this.settings.auto_rotate;
                                    this.idle_secs = 0;
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(t.text_secondary)
                                    .child("轮换间隔"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.))
                                    .when(!self.settings.auto_rotate, |row| row.opacity(0.45))
                                    .children(rotate_options.into_iter().map(|secs| {
                                        segmented_option(
                                            "rotate-sec",
                                            match secs {
                                                10 => "10 秒",
                                                15 => "15 秒",
                                                30 => "30 秒",
                                                _ => "60 秒",
                                            },
                                            self.settings.rotate_secs == secs,
                                            t,
                                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                this.settings.rotate_secs = secs;
                                                this.idle_secs = 0;
                                                let _ = this.settings.save();
                                                cx.notify();
                                            }),
                                        )
                                    })),
                            ),
                    )
                    .child(hline(t))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("波浪进度动画"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child("下载与安装时显示 M3 风格的弹性波形"),
                                    ),
                            )
                            .child(toggle_switch(
                                "toggle-wave",
                                self.settings.wave_motion,
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.wave_motion = !this.settings.wave_motion;
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("减少动效"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_muted)
                                            .child("关闭弹簧过渡与波形扫描，适合低功耗环境"),
                                    ),
                            )
                            .child(toggle_switch(
                                "toggle-motion",
                                self.settings.reduce_motion,
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.reduce_motion = !this.settings.reduce_motion;
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .w(px(340.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(t, "壁纸", "壁纸决定 M3 动态主题色"))
                            .children(self.wallpapers.iter().enumerate().map(
                                |(index, wallpaper)| {
                                    let selected = index == self.current;
                                    let title = wallpaper.title;
                                    let subtitle = wallpaper.subtitle;
                                    let swatch = wallpaper.palette.accent;
                                    div()
                                        .id(("wallpaper-opt", index))
                                        .rounded(px(16.))
                                        .border_1()
                                        .border_color(if selected {
                                            t.selected_border
                                        } else {
                                            t.border_soft
                                        })
                                        .when(selected, |row| row.bg(t.selected))
                                        .when(!selected, |row| row.bg(t.surface_dim))
                                        .px(px(12.))
                                        .py(px(10.))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.))
                                        .cursor_pointer()
                                        .hover(move |s| {
                                            s.bg(if selected { t.selected } else { t.row_hover })
                                        })
                                        .on_click(cx.listener(
                                            move |this, _: &ClickEvent, _, cx| {
                                                this.select_wallpaper(index, cx);
                                            },
                                        ))
                                        .child(
                                            div()
                                                .size(px(28.))
                                                .rounded(px(9.))
                                                .bg(swatch)
                                                .border_1()
                                                .border_color(t.border),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .flex()
                                                .flex_col()
                                                .gap(px(1.))
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_color(t.text)
                                                        .child(title),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(10.5))
                                                        .text_color(t.text_muted)
                                                        .child(subtitle),
                                                ),
                                        )
                                        .when(selected, |row| {
                                            row.child(icon(AppIcon::Check, 15., t.accent))
                                        })
                                },
                            )),
                    )
                    .child(
                        card(t)
                            .p(px(18.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(section_title(t, "本地存储", "配置与日志位置"))
                            .child(
                                div()
                                    .font_family(DATA_FONT)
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
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.reset_app_settings(cx);
                                        }),
                                    )),
                            ),
                    ),
            )
    }

    fn render_ww_config(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    .font_family(DATA_FONT)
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
                            .font_family(DATA_FONT)
                            .text_size(px(11.5))
                            .text_color(value_color)
                            .child(value),
                    )
            }))
    }

    fn render_tier_popover(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let has_path = self.effective_path().is_some();
        div()
            .id("tier-popover")
            .absolute()
            .left(px(112.))
            .bottom(px(86.))
            .w(px(380.))
            .rounded(px(22.))
            .bg(t.panel_strong)
            .border_1()
            .border_color(t.border)
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .with_animation(
                "tier-popover-anim",
                motion::spring_animation(),
                |el, delta| {
                    el.opacity(motion::enter_alpha(delta))
                        .top(motion::enter_offset(delta, 10.0))
                },
            )
            .child(
                div()
                    .px(px(10.))
                    .pt(px(6.))
                    .pb(px(8.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.text_muted)
                            .child("选择画质档位"),
                    )
                    .child(icon_button(
                        "tier-close",
                        AppIcon::Close,
                        13.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.tier_open = false;
                            cx.notify();
                        }),
                    )),
            )
            .children(
                TIER_META
                    .iter()
                    .enumerate()
                    .map(|(index, (key, name, feel, size))| {
                        let resource = self.resources.as_ref().and_then(|rows| {
                            rows.iter().find(|row| row.tier.eq_ignore_ascii_case(key))
                        });
                        let active = resource.is_some_and(|row| row.active);
                        let installed = resource.is_some_and(|row| row.installed());
                        let preview = self.tier_index == index;
                        let state_text = resource
                            .map(|row| row.state_label())
                            .unwrap_or(if preview { "当前预览" } else { "未读取" });
                        let tier_key = (*key).to_string();
                        soft_card(t)
                            .id(("tier-option", index))
                            .px(px(12.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .when(active || preview, |row| row.bg(t.selected))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.tier_open = false;
                                if active || preview {
                                    cx.notify();
                                    return;
                                }
                                if installed && this.effective_path().is_some() {
                                    this.use_tier(&tier_key, cx);
                                } else if has_path && this.resources.is_some() {
                                    this.ask_install_tier(&tier_key, cx);
                                } else {
                                    this.select_tier_preview(index, cx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(44.))
                                    .h(px(44.))
                                    .rounded(px(13.))
                                    .bg(if active || preview {
                                        t.primary_container
                                    } else {
                                        t.secondary_container
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .font_family(DATA_FONT)
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if active || preview {
                                                t.accent
                                            } else {
                                                t.text_secondary
                                            })
                                            .child(key.to_string()),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(format!("{key} · {name} · {feel}")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child(format!("{size} · {state_text}")),
                                    ),
                            )
                            .child(
                                div()
                                    .size(px(20.))
                                    .rounded_full()
                                    .border_1()
                                    .border_color(if active || preview {
                                        t.accent
                                    } else {
                                        t.border
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(active || preview, |dot| {
                                        dot.child(div().size(px(9.)).rounded_full().bg(t.accent))
                                    }),
                            )
                    }),
            )
    }

    fn render_modal(
        &self,
        t: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content: gpui_kit::AnyElement = match &self.modal {
            Modal::None => div().into_any_element(),
            Modal::Confirm(dialog) => {
                let dialog = dialog.clone();
                let action = dialog.action.clone();
                let title = dialog.title.clone();
                let message = dialog.message.clone();
                let confirm_label = dialog.confirm_label.clone();
                let danger = dialog.danger;
                card(t)
                    .w(px(440.))
                    .bg(t.panel_strong)
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .size(px(36.))
                                    .rounded_full()
                                    .bg(if danger {
                                        t.error_container
                                    } else {
                                        t.primary_container
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon(
                                        if danger {
                                            AppIcon::Warning
                                        } else {
                                            AppIcon::Info
                                        },
                                        17.,
                                        if danger { t.error } else { t.accent },
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(21.))
                            .text_color(t.text_secondary)
                            .child(message),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.))
                            .child(small_button(
                                "modal-cancel",
                                "取消",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                            ))
                            .child(small_button(
                                "modal-confirm",
                                confirm_label,
                                if danger {
                                    ButtonKind::Danger
                                } else {
                                    ButtonKind::Filled
                                },
                                t,
                                false,
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    let action = action.clone();
                                    this.confirm_action(action, cx);
                                }),
                            )),
                    )
                    .into_any_element()
            }
            Modal::EditConfig { key, description } => {
                let key = key.clone();
                let key_for_save = key.clone();
                let description = description.clone();
                card(t)
                    .w(px(480.))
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
                            .child("编辑 ww-manager 配置"),
                    )
                    .child(
                        div()
                            .font_family(DATA_FONT)
                            .text_size(px(12.))
                            .text_color(t.accent)
                            .child(key),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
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
                            .child(Input::new(&self.text_input).id("config-input").w_full()),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("布尔值请输入 true/false，数字直接输入，字符串可直接输入；保存后立即写入 ww-manager。"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.))
                            .child(small_button(
                                "edit-cancel",
                                "取消",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                            ))
                            .child(small_button(
                                "edit-save",
                                "保存",
                                ButtonKind::Filled,
                                t,
                                self.config_mutating,
                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.save_config_edit(&key_for_save, cx);
                                }),
                            )),
                    )
                    .into_any_element()
            }
            Modal::EditGameDir => card(t)
                .w(px(480.))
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
                        .child("设置游戏目录"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(20.))
                        .text_color(t.text_muted)
                        .child("填写《鸣潮》游戏安装根目录（包含游戏可执行文件的目录）。此路径保存在启动器应用设置中，会作为 game_path 传给 ww-manager。"),
                )
                .child(
                    div()
                        .rounded(px(12.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.border)
                        .px(px(10.))
                        .py(px(6.))
                        .child(Input::new(&self.text_input).id("game-dir-input").w_full()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.))
                        .child(small_button(
                            "dir-cancel",
                            "取消",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                        ))
                        .child(small_button(
                            "dir-save",
                            "保存目录",
                            ButtonKind::Filled,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.save_game_dir(window, cx);
                            }),
                        )),
                )
                .into_any_element(),
            Modal::Log(lookup) => {
                let url = lookup.url.clone().unwrap_or_default();
                let reason = match lookup.reason.as_deref() {
                    Some("log_missing") => "未找到 game.log，请先启动一次游戏。".to_string(),
                    Some("url_not_found") => "已找到 game.log，但未解析出抽卡记录链接。".to_string(),
                    Some(other) => other.to_string(),
                    None => "未找到日志链接".to_string(),
                };
                let found = lookup.found && lookup.url.is_some();
                card(t)
                    .w(px(520.))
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
                            .child("游戏日志"),
                    )
                    .child(if found {
                        div()
                            .rounded(px(12.))
                            .bg(t.input)
                            .border_1()
                            .border_color(t.border)
                            .px(px(12.))
                            .py(px(10.))
                            .font_family(DATA_FONT)
                            .text_size(px(11.5))
                            .text_color(t.text_secondary)
                            .child(url.clone())
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(13.))
                            .text_color(t.text_muted)
                            .child(reason)
                            .into_any_element()
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.))
                            .when(found, |row| {
                                let url = url.clone();
                                row.child(small_button(
                                    "log-copy",
                                    "复制链接",
                                    ButtonKind::Tonal,
                                    t,
                                    false,
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            url.clone(),
                                        ));
                                        this.notify_ok("已复制日志链接");
                                        cx.notify();
                                    }),
                                ))
                            })
                            .child(small_button(
                                "log-close",
                                "关闭",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                            )),
                    )
                    .into_any_element()
            }
        };

        let modal_key: usize = match &self.modal {
            Modal::None => 0,
            Modal::Confirm(_) => 1,
            Modal::EditConfig { .. } => 2,
            Modal::EditGameDir => 3,
            Modal::Log(_) => 4,
        };
        let _ = window;
        div()
            .id("modal-scrim")
            .absolute()
            .inset_0()
            .bg(t.scrim)
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                if matches!(
                    this.modal,
                    Modal::Confirm(_) | Modal::EditConfig { .. } | Modal::EditGameDir
                ) {
                    this.modal = Modal::None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .relative()
                    .id(ElementId::named_usize("modal-card-box", modal_key))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .with_animation(
                        ElementId::named_usize("modal-card", modal_key),
                        motion::spring_animation(),
                        |el, delta| {
                            el.opacity(motion::enter_alpha(delta))
                                .top(motion::enter_offset(delta, 14.0))
                        },
                    )
                    .child(content),
            )
    }

    fn render_toast(&self, t: Palette) -> impl IntoElement {
        let Some(toast) = &self.toast else {
            return div();
        };
        let (color, glyph) = match toast.kind {
            ToastKind::Success => (t.success, AppIcon::Check),
            ToastKind::Error => (t.error, AppIcon::Warning),
        };
        div()
            .absolute()
            .left(px(0.))
            .right(px(0.))
            .bottom(px(78.))
            .flex()
            .justify_center()
            .child(
                div()
                    .id("toast")
                    .h(px(42.))
                    .px(px(16.))
                    .rounded_full()
                    .bg(t.toast)
                    .border_1()
                    .border_color(color.opacity(0.45))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(9.))
                    .with_animation(
                        ElementId::named_usize("toast-anim", self.toast_seq as usize),
                        motion::spring_animation(),
                        |el, delta| {
                            el.opacity(motion::enter_alpha(delta))
                                .top(motion::enter_offset(delta, 12.0))
                        },
                    )
                    .child(icon(glyph, 15., color))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text)
                            .child(toast.message.clone()),
                    ),
            )
    }
}

impl Render for LauncherView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.palette();
        let wallpaper = &self.wallpapers[self.current];
        let path = wallpaper.path.clone();
        let close_tier_overlay = !matches!(self.modal, Modal::None);
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.ink)
            .font_family(SANS)
            .text_color(t.text)
            .child(
                img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(rgba(0x00000000), 0.28),
                linear_color_stop(rgba(0x000000AA), 1.0),
            )))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_row()
                    .child(self.render_nav(t, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(self.render_topbar(t, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_h(px(0.))
                                    .relative()
                                    .child(self.render_page(t, cx)),
                            )
                            .child(self.render_footer(t, cx)),
                    ),
            )
            .when(self.tier_open && !close_tier_overlay, |root| {
                root.child(
                    div()
                        .id("tier-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.tier_open = false;
                            cx.notify();
                        })),
                )
                .child(div().relative().child(self.render_tier_popover(t, cx)))
            })
            .when(!matches!(self.modal, Modal::None), |root| {
                root.child(self.render_modal(t, window, cx))
            })
            .when(self.toast.is_some(), |root| {
                root.child(self.render_toast(t))
            })
    }
}
