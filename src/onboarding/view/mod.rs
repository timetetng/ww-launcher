use std::path::{Path, PathBuf};

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{ClickEvent, FontWeight, Hsla, ObjectFit, Window, div, img, px};
use ww_launcher::backend::BackendConfig;
use ww_launcher::managed;

use super::paths::resolved_game_dir;
use crate::app::{LauncherView, ProgressView};
use crate::components::{ButtonKind, card, hline, progress_bar, segmented_option, small_button};
use crate::icons::{AppIcon, icon};
use crate::model::format_bytes;
use crate::ops;
use crate::theme::{Palette, parse_hex_color};
use crate::wallpaper;

use super::state::OnboardingBranch;

fn rgb_hsla(rgb: [u8; 3]) -> Hsla {
    Hsla::from(gpui_kit::rgba(
        ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | 0xFF,
    ))
}

fn step_chip(
    t: Palette,
    index: usize,
    label: &'static str,
    active: bool,
    done: bool,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(6.))
        .rounded_full()
        .bg(if active {
            t.primary_container
        } else {
            t.surface_dim
        })
        .border_1()
        .border_color(if active {
            t.accent.opacity(0.5)
        } else {
            t.border_soft
        })
        .when(done, |chip| chip.opacity(0.82))
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(if done {
                    t.accent
                } else if active {
                    t.primary_container
                } else {
                    t.secondary_container
                })
                .flex()
                .items_center()
                .justify_center()
                .child(if done {
                    icon(AppIcon::Check, 11., t.on_accent).into_any_element()
                } else {
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active {
                            t.on_primary_container
                        } else {
                            t.text_muted
                        })
                        .child((index + 1).to_string())
                        .into_any_element()
                }),
        )
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { t.text } else { t.text_muted })
                .child(label),
        )
}

fn check_copy(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.))
        .rounded(px(12.))
        .bg(t.surface_dim)
        .border_1()
        .border_color(t.border_soft)
        .px(px(12.))
        .py(px(10.))
        .child(icon(AppIcon::Check, 14., t.success))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(t.text_secondary)
                .child(text.into()),
        )
}

fn paragraph(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .text_size(px(12.5))
        .line_height(px(19.))
        .text_color(t.text_secondary)
        .child(text.into())
}

fn hint(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .text_size(px(11.5))
        .line_height(px(18.))
        .text_color(t.text_muted)
        .child(text.into())
}

fn inline_warning(t: Palette, text: impl Into<String>) -> impl IntoElement {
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
                .child(text.into()),
        )
}

mod step_backend;
mod step_game_dir;
mod step_icons;
mod step_runtime;
mod step_wallpaper;

impl LauncherView {
    pub(crate) fn render_onboarding(
        &self,
        t: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        use crate::components::button;

        let _ = window;
        let state = &self.onboarding;
        let step = state.step;
        let locked = self.onboarding_locked();
        let runtime_name = if cfg!(windows) {
            "Windows 运行环境"
        } else {
            "Linux 运行环境"
        };
        let title = match step {
            0 => "初始化启动台 · 后端 ww-manager",
            1 => "初始化启动台 · 游戏目录",
            2 => "安装引导",
            3 => "初始化启动台 · 壁纸与主题",
            _ => "初始化启动台 · 图标资源",
        };
        let subtitle = match step {
            2 => "逐步完成运行环境检查。所有内容都装在本机，不会改动游戏存档。",
            4 => "预下载角色、武器、信物、层背景与每日图标。可选，也可以稍后在设置中补齐。",
            _ => {
                "按步骤准备 ww-manager 后端、游戏目录、运行环境、壁纸主题与图标缓存。所有内容都装在本机，不会改动游戏存档。"
            }
        };

        let body = match step {
            0 => self.render_onboarding_backend(t, cx),
            1 => self.render_onboarding_game_dir(t, cx),
            2 => self.render_onboarding_runtime(t, cx),
            3 => self.render_onboarding_wallpaper(t, cx),
            _ => self.render_onboarding_icons(t, cx),
        };

        let footnote = match step {
            0 => "先安装或连接 ww-manager 后端。",
            1 => {
                if state.branch == Some(OnboardingBranch::New) {
                    "选择下载目标目录后继续。"
                } else {
                    "确认游戏目录后继续。"
                }
            }
            2 => {
                if self.setup.as_ref().is_some_and(|setup| setup.prefix_ready) {
                    if cfg!(windows) {
                        "运行环境已就绪。"
                    } else {
                        "Linux 运行环境已就绪。"
                    }
                } else {
                    "可以现在检查，也可以稍后在安装页中检查。"
                }
            }
            3 => "选择壁纸后进入图标资源步骤。",
            _ => "图标预下载可以跳过，稍后在设置中补齐。",
        };

        let can_next = match step {
            0 => self.backend.is_some(),
            1 => state.branch.is_some() && self.onboarding_dir_candidate(cx).is_some(),
            2 => true,
            _ => true,
        };
        let next_label = match step {
            0 | 1 | 3 => "下一步",
            2 => {
                let ready = self.setup.as_ref().is_some_and(|setup| {
                    (cfg!(windows) || setup.proton_dir.is_some()) && setup.prefix_ready
                });
                if ready {
                    "下一步"
                } else {
                    "稍后安装，下一步"
                }
            }
            _ => "进入启动台",
        };

        card(t)
            .w(px(740.))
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
                    .child(
                        div()
                            .relative()
                            .size(px(36.))
                            .rounded_full()
                            .bg(t.primary_container)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(AppIcon::Orbit, 34., t.accent).absolute().inset_0())
                            .child(icon(AppIcon::Star, 19., t.gold)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(17.))
                                    .text_color(t.text_muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(step_chip(t, 0, "后端 ww-manager", step == 0, step > 0))
                    .child(step_chip(t, 1, "游戏目录", step == 1, step > 1))
                    .child(step_chip(
                        t,
                        2,
                        runtime_name,
                        step == 2,
                        step > 2 || (step > 1 && state.branch == Some(OnboardingBranch::New)),
                    ))
                    .child(step_chip(t, 3, "壁纸与主题", step == 3, step > 3))
                    .child(step_chip(t, 4, "图标资源", step == 4, false)),
            )
            .child(hline(t))
            .child(
                div()
                    .id("onboarding-body")
                    .max_h(px(430.))
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(body),
            )
            .when_some(state.error.clone(), |dialog, error| {
                dialog.child(inline_warning(t, error))
            })
            .child(hline(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(11.5))
                            .text_color(t.text_faint)
                            .child(footnote),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(small_button(
                                "onboarding-skip",
                                "稍后再说",
                                ButtonKind::Outline,
                                t,
                                locked,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.dismiss_onboarding(cx);
                                }),
                            ))
                            .when(step > 0, |row| {
                                row.child(small_button(
                                    "onboarding-back",
                                    "上一步",
                                    ButtonKind::Outline,
                                    t,
                                    locked,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.onboarding_back(cx);
                                    }),
                                ))
                            })
                            .child(button(
                                "onboarding-next",
                                next_label,
                                ButtonKind::Filled,
                                t,
                                locked || !can_next,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.onboarding_next(cx);
                                }),
                            )),
                    ),
            )
            .into_any_element()
    }
}
