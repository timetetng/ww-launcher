use super::*;

impl LauncherView {
    pub(super) fn render_modal_wallpaper(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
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
        let progress_view = self
            .wallpaper_progress
            .as_ref()
            .map(|progress| ProgressView {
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
                total: (progress.total_bytes > 0).then_some(progress.total_bytes as f64),
                speed: None,
                seq: 0,
                file: if progress.file.is_empty() {
                    None
                } else {
                    Some(progress.file.clone())
                },
                action: None,
                downloading: None,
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
}
