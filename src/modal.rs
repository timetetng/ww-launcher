use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{AnimationExt, ClickEvent, ClipboardItem, ElementId, FontWeight, Window, div, px};
use ww_launcher::backend::BackendConfig;

use crate::app::{ConfirmAction, LauncherView, Modal, ProgressView, ToastKind};
use crate::components::{
    ButtonKind, card, hline, icon_button, progress_bar, segmented_option, small_button,
};
use crate::icons::{AppIcon, icon};
use crate::model::format_bytes;
use crate::motion;
use crate::theme::Palette;

fn backend_fact(
    t: Palette,
    label: &'static str,
    value: String,
    highlight: bool,
) -> impl IntoElement {
    div()
        .flex_1()
        .min_w(px(0.))
        .rounded(px(12.))
        .bg(t.surface_dim)
        .border_1()
        .border_color(t.border_soft)
        .px(px(12.))
        .py(px(9.))
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(t.text_faint)
                .child(label),
        )
        .child(
            div()
                .font_family(crate::app::data_font())
                .text_size(px(12.))
                .text_color(if highlight { t.gold } else { t.text })
                .text_ellipsis()
                .child(value),
        )
}

impl LauncherView {
    pub(crate) fn render_modal(
        &self,
        t: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content: gpui_kit::AnyElement = match &self.modal {
            Modal::None => div().into_any_element(),
            Modal::Onboarding => self.render_onboarding(t, window, cx),
            Modal::Confirm(dialog) => {
                let dialog = dialog.clone();
                let action = dialog.action.clone();
                let title = dialog.title.clone();
                let message = dialog.message.clone();
                let confirm_label = dialog.confirm_label.clone();
                let danger = dialog.danger;
                let rememberable = matches!(&action, ConfirmAction::Checkout(_));
                let remember = self.confirm_remember;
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
                    .when(rememberable, |dialog| {
                        dialog.child(
                            div()
                                .id("confirm-remember")
                                .rounded(px(8.))
                                .px(px(6.))
                                .py(px(4.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .hover(move |style| style.bg(t.row_hover))
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.confirm_remember = !this.confirm_remember;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .size(px(16.))
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(if remember { t.accent } else { t.border })
                                        .when(remember, |mark| mark.bg(t.accent))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(remember, |mark| {
                                            mark.child(icon(AppIcon::Check, 11., t.on_accent))
                                        }),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(t.text_secondary)
                                        .child("以后切换服务器不再提示"),
                                ),
                        )
                    })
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
                            .font_family(crate::app::data_font())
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
            Modal::EditMeta(field) => {
                let field = *field;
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
                            .child(field.title()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(19.))
                            .text_color(t.text_muted)
                            .child(field.description()),
                    )
                    .child(
                        div()
                            .rounded(px(12.))
                            .bg(t.input)
                            .border_1()
                            .border_color(t.border)
                            .px(px(10.))
                            .py(px(6.))
                            .child(Input::new(&self.text_input).id("meta-input").w_full()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .gap(px(8.))
                            .child(small_button(
                                "meta-cancel",
                                "取消",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                            ))
                            .child(small_button(
                                "meta-save",
                                "保存",
                                ButtonKind::Filled,
                                t,
                                false,
                                cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.save_meta_edit(field, window, cx);
                                }),
                            )),
                    )
                    .into_any_element()
            }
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
                            .font_family(crate::app::data_font())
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
            Modal::Wallpaper => {
                let pack = &self.wallpaper_pack;
                let installed = pack.installed_count;
                let total = pack.total_count;
                let total_bytes = pack.total_bytes;
                let installed_bytes = pack.installed_bytes;
                let pack_dir = pack.dir.display().to_string();
                let complete = pack.complete;
                let busy = self.wallpaper_busy;
                let pick_busy = self.wallpaper_pick_busy;
                let bg_source = self.settings.wallpaper_source.as_str();
                let custom_kind = self.settings.custom_wallpaper_kind.as_deref();
                let custom_path = self.settings.custom_wallpaper_path.clone();
                let custom_count = self.custom_images.len();
                let progress_view = self.wallpaper_progress.as_ref().map(|progress| {
                    ProgressView {
                        kind: None,
                        label: if progress.file.is_empty() {
                            format!(
                                "正在拉取壁纸包 {}/{} · 校验完成",
                                progress.index, progress.count
                            )
                        } else {
                            format!(
                                "正在拉取壁纸包 {}/{} · {}",
                                progress.index, progress.count, progress.file
                            )
                        },
                        completed: progress.completed_bytes as f64,
                        total: (progress.total_bytes > 0)
                            .then_some(progress.total_bytes as f64),
                        speed: None,
                        seq: 0,
                        file: if progress.file.is_empty() {
                            None
                        } else {
                            Some(progress.file.clone())
                        },
                        action: None,
                        downloading: None,
                    }
                });
                let fetch_label = if busy {
                    "正在拉取…".to_string()
                } else if complete {
                    "壁纸包已完整".to_string()
                } else if installed > 0 {
                    format!("继续拉取（{installed}/{total}）")
                } else {
                    format!("拉取壁纸包 · {}", format_bytes(total_bytes))
                };
                let fetch_disabled = busy || pick_busy || total == 0 || complete;
                let source_busy = busy || pick_busy;
                let summary = if let Some(path) = custom_path.as_deref() {
                    let kind_label = if custom_kind == Some("directory") {
                        "目录"
                    } else {
                        "单张"
                    };
                    if bg_source == "custom" {
                        format!("正在使用自定义背景：{kind_label} · {custom_count} 张")
                    } else {
                        format!(
                            "自定义背景已保存（{kind_label} · {custom_count} 张），当前使用官方壁纸包。路径：{path}"
                        )
                    }
                } else {
                    "还没有自定义背景；只读取所选目录第一层的 jpg / jpeg / png / webp / gif / bmp 图片，不改动原文件。".to_string()
                };
                card(t)
                    .w(px(640.))
                    .bg(t.panel_strong)
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(icon(AppIcon::Download, 18., t.accent))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child("壁纸与背景"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .line_height(px(19.))
                            .text_color(t.text_muted)
                            .child("拉取官方壁纸包，或把本地目录/单张图片直接设为背景；只读取所选目录第一层的图片，不改动原文件。"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .rounded(px(14.))
                                    .bg(t.surface_dim)
                                    .border_1()
                                    .border_color(t.border_soft)
                                    .px(px(12.))
                                    .py(px(9.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_faint)
                                            .child("已下载"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(12.)
                                            )
                                            .text_color(t.text)
                                            .child(format!("{installed} / {total} 张")),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .rounded(px(14.))
                                    .bg(t.surface_dim)
                                    .border_1()
                                    .border_color(t.border_soft)
                                    .px(px(12.))
                                    .py(px(9.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(t.text_faint)
                                            .child("占用空间"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(12.))
                                            .text_color(t.text)
                                            .child(format!(
                                                "{} / {}",
                                                format_bytes(installed_bytes),
                                                format_bytes(total_bytes)
                                            )),
                                    ),
                            ),
                    )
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
                                    .child("存放位置"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .font_family(crate::app::data_font())
                                    .text_size(px(10.5))
                                    .text_color(t.text_muted)
                                    .text_ellipsis()
                                    .child(pack_dir),
                            ),
                    )
                    .when_some(progress_view.as_ref(), |dialog, progress| {
                        dialog.child(progress_bar(
                            t,
                            Some(progress),
                            self.wave_phase,
                            self.progress_style(),
                            self.wave_motion_allowed(),
                            true,
                            true,
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .when(installed > 0, |row| {
                                row.child(small_button(
                                    "wallpaper-remove",
                                    "删除已下载",
                                    ButtonKind::Outline,
                                    t,
                                    busy || pick_busy,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.remove_wallpaper_pack(cx);
                                    }),
                                ))
                            })
                            .child(small_button(
                                "wallpaper-fetch",
                                fetch_label,
                                ButtonKind::Filled,
                                t,
                                fetch_disabled,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.start_wallpaper_fetch(cx);
                                }),
                            ))
                            .when(busy, |row| {
                                row.child(small_button(
                                    "wallpaper-cancel",
                                    "取消下载",
                                    ButtonKind::Outline,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.request_cancel(cx);
                                    }),
                                ))
                            })
                            .child(small_button(
                                "wallpaper-close",
                                "关闭",
                                ButtonKind::Outline,
                                t,
                                busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.close_modal(cx);
                                }),
                            )),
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
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child("背景来源"),
                            )
                            .child(
                                div()
                                    .h(px(38.))
                                    .px(px(4.))
                                    .rounded_full()
                                    .bg(t.panel)
                                    .border_1()
                                    .border_color(t.border)
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(2.))
                                    .when(custom_kind.is_none(), |row| row.opacity(0.5))
                                    .child(segmented_option(
                                        "wp-source-official",
                                        "官方壁纸包",
                                        bg_source == "official",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.set_wallpaper_source("official", cx);
                                        }),
                                    ))
                                    .child(segmented_option(
                                        "wp-source-custom",
                                        "自定义本地图片",
                                        bg_source == "custom",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.set_wallpaper_source("custom", cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(18.))
                            .text_color(t.text_muted)
                            .child(summary),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(small_button(
                                "wp-pick-dir",
                                "选择本地目录",
                                ButtonKind::Outline,
                                t,
                                source_busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.start_wallpaper_picker("directory", cx);
                                }),
                            ))
                            .child(small_button(
                                "wp-pick-file",
                                "选择单张图片",
                                ButtonKind::Outline,
                                t,
                                source_busy,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.start_wallpaper_picker("file", cx);
                                }),
                            ))
                            .child(small_button(
                                "wp-path-input",
                                "手动输入路径",
                                ButtonKind::Text,
                                t,
                                source_busy,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_wallpaper_path_editor(window, cx);
                                }),
                            ))
                            .when(custom_path.is_some(), |row| {
                                row.child(small_button(
                                    "wp-clear-custom",
                                    "清除自定义",
                                    ButtonKind::Outline,
                                    t,
                                    source_busy,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.clear_custom_wallpaper(cx);
                                    }),
                                ))
                            }),
                    )
                    .into_any_element()
            }
            Modal::Backend => {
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
                let managed_backend =
                    ww_launcher::managed::is_managed(std::path::Path::new(&program));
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
                            .child(backend_fact(t, "最新版本", latest.clone(), update_available))
                            .child(backend_fact(t, "后端命令", program, false)),
                    )
                    .child(backend_fact(
                        t,
                        "游戏目录",
                        game_dir,
                        false,
                    ))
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
            Modal::EditUpdateMirror(field) => {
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
                            .child(Input::new(&self.text_input).id("update-mirror-input").w_full()),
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
            Modal::EditThemeColor => card(t)
                .w(px(460.))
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
                        .child("自定义主题色"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(20.))
                        .text_color(t.text_muted)
                        .child("输入十六进制颜色（例如 #7FE0E6 或 #7EE），将生成整组 Material 配色并覆盖壁纸取色。"),
                )
                .child(
                    div()
                        .rounded(px(12.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.border)
                        .px(px(10.))
                        .py(px(6.))
                        .child(Input::new(&self.text_input).id("theme-color-input").w_full()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.))
                        .child(small_button(
                            "theme-color-cancel",
                            "取消",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.modal = Modal::None;
                                cx.notify();
                            }),
                        ))
                        .child(small_button(
                            "theme-color-save",
                            "应用颜色",
                            ButtonKind::Filled,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.save_theme_color(cx);
                            }),
                        )),
                )
                .into_any_element(),
            Modal::FontPicker(target) => {
                let target = *target;
                let current = match target {
                    crate::app::FontTarget::Ui => self.settings.ui_font.clone(),
                    crate::app::FontTarget::Data => self.settings.data_font.clone(),
                };
                let title = match target {
                    crate::app::FontTarget::Ui => "选择界面字体",
                    crate::app::FontTarget::Data => "选择等宽数据字体",
                };
                let query = self.font_search.read(cx).value().trim().to_lowercase();
                let total_fonts = self.system_fonts.len();
                let fonts: Vec<String> = self
                    .system_fonts
                    .iter()
                    .filter(|font| query.is_empty() || font.to_lowercase().contains(&query))
                    .cloned()
                    .collect();
                card(t)
                    .w(px(540.))
                    .bg(t.panel_strong)
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(title),
                            )
                            .child(icon_button(
                                "font-picker-close",
                                AppIcon::Close,
                                14.,
                                t,
                                t.chip_hover,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.modal = Modal::None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child(format!(
                                "从 {} 款已安装字体中选择，当前：{}",
                                total_fonts, current
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child("搜索字体"),
                            )
                            .child(Input::new(&self.font_search).id("font-picker-search").w_full()),
                    )
                    .child(
                        div()
                            .id("font-picker-list")
                            .h(px(340.))
                            .overflow_y_scrollbar()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .children(fonts.into_iter().map(|font| {
                                let selected = font == current;
                                let label = font.clone();
                                let font_for_click = font.clone();
                                div()
                                    .id(format!("font-option-{font}"))
                                    .px(px(12.))
                                    .py(px(9.))
                                    .rounded(px(12.))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.))
                                    .when(selected, |row| row.bg(t.selected))
                                    .when(!selected, |row| row.hover(move |style| style.bg(t.row_hover)))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.select_font(target, font_for_click.clone(), cx);
                                    }))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .font_family(font.clone())
                                                    .text_size(px(14.))
                                                    .text_color(t.text)
                                                    .child(label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .font_family(font.clone())
                                                    .text_size(px(11.))
                                                    .text_color(t.text_muted)
                                                    .child("潮汐驾驶台 Aa 123"),
                                            ),
                                    )
                                    .when(selected, |row| {
                                        row.child(icon(AppIcon::Check, 16., t.accent))
                                    })
                            })),
                    )
                    .into_any_element()
            }
            Modal::WallpaperPath => card(t)
                .w(px(560.))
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
                        .child("输入本地壁纸路径"),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(20.))
                        .text_color(t.text_muted)
                        .child("填写单张图片或文件夹的完整路径，支持 jpg / jpeg / png / webp / gif / bmp；文件夹只读取第一层。支持 ~/ 开头。"),
                )
                .child(
                    div()
                        .rounded(px(12.))
                        .bg(t.input)
                        .border_1()
                        .border_color(t.border)
                        .px(px(10.))
                        .py(px(6.))
                        .child(Input::new(&self.text_input).id("wallpaper-path-input").w_full()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.))
                        .child(small_button(
                            "wallpaper-path-cancel",
                            "取消",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.modal = Modal::Wallpaper;
                                cx.notify();
                            }),
                        ))
                        .child(small_button(
                            "wallpaper-path-save",
                            "保存路径",
                            ButtonKind::Filled,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.save_wallpaper_path(cx);
                            }),
                        )),
                )
                .into_any_element(),
        };

        let modal_key: usize = match &self.modal {
            Modal::None => 0,
            Modal::Confirm(_) => 1,
            Modal::EditConfig { .. } => 2,
            Modal::EditGameDir => 3,
            Modal::EditMeta(_) => 4,
            Modal::Log(_) => 5,
            Modal::Wallpaper => 6,
            Modal::WallpaperPath => 7,
            Modal::Backend => 8,
            Modal::FontPicker(_) => 9,
            Modal::EditThemeColor => 10,
            Modal::Onboarding => 11,
            Modal::EditUpdateMirror(_) => 12,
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
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| match this.modal {
                Modal::Confirm(_)
                | Modal::EditConfig { .. }
                | Modal::EditGameDir
                | Modal::EditMeta(_) => {
                    this.modal = Modal::None;
                    cx.notify();
                }
                Modal::Wallpaper if !this.wallpaper_busy => {
                    this.modal = Modal::None;
                    cx.notify();
                }
                Modal::WallpaperPath => {
                    this.modal = Modal::Wallpaper;
                    cx.notify();
                }
                Modal::Backend if !this.tool_updating => {
                    this.modal = Modal::None;
                    cx.notify();
                }
                Modal::FontPicker(_) | Modal::EditThemeColor | Modal::EditUpdateMirror(_) => {
                    this.modal = Modal::None;
                    cx.notify();
                }
                Modal::Onboarding if !this.onboarding_locked() => {
                    this.dismiss_onboarding(cx);
                }
                _ => {}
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

    pub(crate) fn render_toast(&self, t: Palette) -> impl IntoElement {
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
