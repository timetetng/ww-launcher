use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, ClickEvent, ElementId, FontWeight, MouseButton, MouseMoveEvent, MouseUpEvent,
    ObjectFit, Window, div, img, linear_color_stop, linear_gradient, px,
};

use crate::app::{LauncherView, Modal, Page};
use crate::components::{ButtonKind, icon_button, progress_bar, small_button};
use crate::icons::{AppIcon, icon};
use crate::motion;
use crate::theme::Palette;

impl LauncherView {
    fn render_brand(&self, t: Palette) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .relative()
                    .size(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(AppIcon::Orbit, 30., t.accent).absolute().inset_0())
                    .child(icon(AppIcon::Star, 18., t.gold)),
            )
            .child(
                img(crate::app::asset("brand/wuthering-waves-logo.png"))
                    .h(px(26.))
                    .w(px(48.))
                    .object_fit(ObjectFit::Contain),
            )
            .child(div().w(px(1.)).h(px(17.)).bg(t.text_secondary.opacity(0.4)))
            .child(
                div()
                    .font_family(crate::app::ui_font())
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.text_secondary)
                    .child("潮汐驾驶台"),
            )
    }

    fn render_nav_menu(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let items = [
            (Page::Home, AppIcon::Home, "首页"),
            (Page::Install, AppIcon::Download, "安装引导"),
            (Page::Clean, AppIcon::Trash, "残留清理"),
            (Page::Stats, AppIcon::Gauge, "数据统计"),
            (Page::Settings, AppIcon::Settings, "设置"),
        ];
        div()
            .id("nav-menu")
            .w(px(216.))
            .p(px(8.))
            .rounded(px(20.))
            .bg(t.card_bg)
            .border_1()
            .border_color(t.border)
            .flex()
            .flex_col()
            .gap(px(2.))
            .on_click(|_, _, cx| cx.stop_propagation())
            .children(items.into_iter().map(|(page, glyph, label)| {
                let active = self.page == page;
                div()
                    .id(("nav-menu-item", page as usize))
                    .h(px(38.))
                    .px(px(10.))
                    .rounded(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .when(active, |item| item.bg(t.primary_container))
                    .when(!active, |item| {
                        item.hover(move |style| style.bg(t.row_hover))
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.navigate(page, cx);
                    }))
                    .child(icon(
                        glyph,
                        16.,
                        if active {
                            t.on_primary_container
                        } else {
                            t.text_muted
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(if active {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if active {
                                t.on_primary_container
                            } else {
                                t.text_secondary
                            })
                            .child(label),
                    )
            }))
            .child(div().h(px(1.)).my(px(4.)).bg(t.border_soft))
            .child(
                div()
                    .id("nav-menu-log")
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .hover(|style| style.bg(t.row_hover))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.nav_menu_open = false;
                        this.request_log(cx);
                    }))
                    .child(icon(AppIcon::Star, 15., t.text_muted))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_secondary)
                            .child("抽卡记录"),
                    ),
            )
            .child(
                div()
                    .id("nav-menu-update")
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .cursor_pointer()
                    .hover(|style| style.bg(t.row_hover))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.nav_menu_open = false;
                        this.check_updates_manual(cx);
                    }))
                    .child(icon(AppIcon::Refresh, 15., t.text_muted))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(t.text_secondary)
                            .child("检查更新"),
                    ),
            )
    }

    fn render_topbar(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let stamina_badge = if self.page == Page::Home {
            self.render_home_stamina_badge(t, cx)
        } else {
            None
        };
        let wallpaper = &self.wallpapers[self.current];
        let total = self.wallpapers.len();
        let position = self.current + 1;
        let (badge_text, badge_ok) = self.backend_badge();
        let tool_update = self
            .update_check
            .as_ref()
            .is_some_and(|c| c.tool_update_available)
            || self.status.as_ref().is_some_and(|s| s.update_available);
        let badge_color = if !badge_ok {
            t.error
        } else if tool_update {
            t.gold
        } else {
            t.accent
        };
        let chrome = t.panel;
        let chrome_border = t.border;

        div()
            .h(px(76.))
            .px(px(24.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w(px(0.)).child(self.render_brand(t)))
            .child(
                div()
                    .h(px(38.))
                    .px(px(5.))
                    .rounded_full()
                    .bg(chrome)
                    .border_1()
                    .border_color(chrome_border)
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
                            .id("wp-open")
                            .h(px(30.))
                            .px(px(7.))
                            .rounded_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .cursor_pointer()
                            .hover(move |style| style.bg(t.chip_hover))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.open_wallpaper_manager(cx);
                            }))
                            .child(icon(AppIcon::Moon, 13., t.text_secondary))
                            .child(
                                div()
                                    .max_w(px(150.))
                                    .text_size(px(12.))
                                    .text_color(t.text_secondary)
                                    .text_ellipsis()
                                    .child(format!("{} · {}", wallpaper.title, wallpaper.subtitle)),
                            )
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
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
                        "wp-manager",
                        AppIcon::Download,
                        14.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.open_wallpaper_manager(cx);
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
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(8.))
                    .when_some(stamina_badge, |row, badge| row.child(badge))
                    .child(
                        div()
                            .id("backend-badge")
                            .h(px(30.))
                            .px(px(12.))
                            .rounded_full()
                            .bg(chrome)
                            .border_1()
                            .border_color(if badge_ok {
                                chrome_border
                            } else {
                                t.error.opacity(0.5)
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(7.))
                            .cursor_pointer()
                            .hover(move |style| {
                                style.bg(t.chip_hover).border_color(t.accent.opacity(0.6))
                            })
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.open_backend_manager(cx);
                            }))
                            .child(div().size(px(6.)).rounded_full().bg(badge_color))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(if badge_ok && tool_update {
                                        t.gold
                                    } else {
                                        t.text_secondary
                                    })
                                    .child(if !badge_ok {
                                        format!("{badge_text} · 点击重连")
                                    } else if tool_update {
                                        format!("{badge_text} · 可更新")
                                    } else {
                                        badge_text
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .h(px(34.))
                            .rounded(px(13.))
                            .bg(chrome)
                            .border_1()
                            .border_color(chrome_border)
                            .flex()
                            .flex_row()
                            .items_center()
                            .px(px(2.))
                            .child(
                                div()
                                    .id("nav-toggle")
                                    .h(px(28.))
                                    .w(px(32.))
                                    .rounded(px(10.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(t.chip_hover))
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.nav_menu_open = !this.nav_menu_open;
                                        this.tier_open = false;
                                        cx.notify();
                                    }))
                                    .child(icon(
                                        AppIcon::Menu,
                                        16.,
                                        if self.nav_menu_open {
                                            t.accent
                                        } else {
                                            t.text_secondary
                                        },
                                    )),
                            )
                            .child(div().w(px(1.)).h(px(16.)).bg(t.border_soft))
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
                                    .hover(move |s| s.bg(t.error.opacity(0.20)))
                                    .on_click(|_: &ClickEvent, window, _| window.remove_window())
                                    .child(icon(AppIcon::Close, 14., t.text_secondary)),
                            ),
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

    fn render_page_layer(
        &self,
        page: Page,
        t: Palette,
        stats_scale: f32,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let home = page == Page::Home;
        let clean = page == Page::Clean;
        let stats = page == Page::Stats;
        let content = match page {
            Page::Home => self.render_home(t, cx).into_any_element(),
            Page::Install => self.render_install(t, cx).into_any_element(),
            Page::Clean => self.render_clean(t, cx).into_any_element(),
            Page::Stats => self.render_stats(t, stats_scale, cx).into_any_element(),
            Page::Settings => self.render_settings(t, cx).into_any_element(),
        };
        div()
            .id(("page-scroll", page as usize))
            .size_full()
            .when(home || clean, |layer| layer.overflow_hidden())
            .when(!home && !clean, |layer| layer.overflow_y_scroll())
            .when(stats, |layer| layer.bg(t.ink))
            .child(
                div()
                    .id(("page-content", page as usize))
                    .when(home || clean, |inner| inner.size_full())
                    .px(px(if home || stats { 0. } else { 24. }))
                    .pt(px(if home || stats { 0. } else { 8. }))
                    .pb(px(if home || stats {
                        0.
                    } else if clean {
                        16.
                    } else {
                        24.
                    }))
                    .flex()
                    .flex_col()
                    .child(content),
            )
            .into_any_element()
    }

    fn render_page(
        &self,
        t: Palette,
        stats_scale: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let animate = self.settings.tab_animation && !self.settings.reduce_motion;
        let current = self.render_page_layer(self.page, t, stats_scale, cx);
        let seq = self.page_anim_seq;
        let mut stack = div().id("page-stack").relative().size_full();
        if let Some(previous) = self.previous_page.filter(|previous| *previous != self.page) {
            stack = stack.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(self.render_page_layer(previous, t, stats_scale, cx))
                    .with_animation(
                        ElementId::named_usize("page-exit", seq as usize),
                        motion::page_exit_animation(
                            &self.settings.tab_animation_curve,
                            self.settings.tab_animation_bezier,
                            self.settings.tab_animation_speed,
                        ),
                        |el, delta| {
                            el.opacity(motion::exit_alpha(delta))
                                .top(motion::exit_offset(delta, 16.0))
                        },
                    ),
            );
        }
        let incoming = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .block_mouse_except_scroll()
            .child(current)
            .with_animation(
                ElementId::named_usize("page-enter", (seq as usize) * 8 + self.page as usize),
                motion::page_enter_animation(
                    &self.settings.tab_animation_curve,
                    self.settings.tab_animation_bezier,
                    self.settings.tab_animation_speed,
                ),
                move |el, delta| {
                    if animate {
                        el.opacity(motion::enter_alpha(delta))
                            .top(motion::enter_offset(delta, 20.0))
                            .left(motion::enter_offset(delta, 22.0))
                    } else {
                        el
                    }
                },
            );
        stack.child(incoming)
    }

    fn render_footer(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let status_text = if let Some(progress) = &self.progress {
            self.progress_title(progress)
        } else if self.setup_running {
            if cfg!(windows) {
                "正在检查 Windows 运行环境…".into()
            } else {
                "正在安装 Linux 运行环境…".into()
            }
        } else if let Some(error) = &self.backend_error {
            format!("后端错误：{error}")
        } else if let Some(log) = &self.last_log {
            log.clone()
        } else {
            "准备就绪 · ww-manager 作为唯一后端".into()
        };
        let shown_progress = self.effective_progress();
        let show_progress = shown_progress.is_some();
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
                            .font_family(crate::app::data_font())
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(status_text),
                    ),
            )
            .when(show_progress, |footer| {
                footer.child(
                    div()
                        .w(px(320.))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(progress_bar(
                            t,
                            shown_progress.as_ref(),
                            self.wave_phase,
                            self.progress_style(),
                            self.wave_motion_allowed(),
                            true,
                            false,
                        )),
                )
            })
            .when(self.cancel_available(), |footer| {
                footer.child(small_button(
                    "footer-cancel",
                    if self.cancel_requested {
                        "正在取消…"
                    } else {
                        "取消任务"
                    },
                    ButtonKind::Outline,
                    t,
                    self.cancel_requested,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.request_cancel(cx);
                    }),
                ))
            })
    }
}

impl Render for LauncherView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.palette();
        let viewport = window.viewport_size();
        let stats_scale =
            crate::home::stats_scale(f32::from(viewport.width), f32::from(viewport.height));
        let wallpaper = &self.wallpapers[self.current];
        let path = if self.page.uses_wallpaper_blur() {
            crate::app::blurred_wallpaper_path(&wallpaper.path, self.settings.background_blur)
                .unwrap_or_else(|| wallpaper.path.clone())
        } else {
            wallpaper.path.clone()
        };
        let close_tier_overlay = !matches!(self.modal, Modal::None);
        let brightness = self.settings.background_brightness.clamp(20, 100);
        let dim_alpha =
            (((100 - brightness) as f32 / 100.0 * 0.85 * 255.0).round() as u32).min(255);
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(t.ink)
            .font_family(crate::app::ui_font())
            .text_color(t.text)
            .child(
                img(path)
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(t.ink.opacity(dim_alpha as f32 / 255.0)),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(190.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(t.panel.opacity(0.62), 0.0),
                        linear_color_stop(t.panel.opacity(0.0), 1.0),
                    )),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(430.))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(t.panel.opacity(0.0), 0.0),
                        linear_color_stop(t.panel.opacity(0.90), 1.0),
                    )),
            )
            .when(self.page != Page::Home, |root| {
                root.child(div().absolute().inset_0().bg(t.panel.opacity(0.70)))
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .child(self.render_topbar(t, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.))
                            .relative()
                            .child(self.render_page(t, stats_scale, cx)),
                    )
                    .when(self.page != Page::Home, |shell| {
                        shell.child(self.render_footer(t, cx))
                    }),
            )
            .when(self.nav_menu_open && !close_tier_overlay, |root| {
                root.child(
                    div()
                        .id("nav-menu-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .flex()
                        .justify_end()
                        .items_start()
                        .pt(px(62.))
                        .pr(px(24.))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.nav_menu_open = false;
                            cx.notify();
                        }))
                        .child(self.render_nav_menu(t, cx)),
                )
            })
            .when(self.tier_open && !close_tier_overlay, |root| {
                root.child(
                    div()
                        .id("tier-overlay")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(t.scrim)
                        .flex()
                        .items_center()
                        .justify_center()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.tier_open = false;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .id("tier-popover-wrap")
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(self.render_tier_popover(t, cx)),
                        ),
                )
            })
            .when(!matches!(self.modal, Modal::None), |root| {
                root.child(self.render_modal(t, window, cx))
            })
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.bezier_drag.take().is_some() {
                        let _ = this.settings.save();
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.bezier_drag.is_some() && event.pressed_button != Some(MouseButton::Left) {
                    this.bezier_drag = None;
                    let _ = this.settings.save();
                    cx.notify();
                }
            }))
            .when(self.toast.is_some(), |root| {
                root.child(self.render_toast(t))
            })
    }
}
