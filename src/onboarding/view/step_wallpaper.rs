use super::*;

impl LauncherView {
    pub(super) fn render_onboarding_wallpaper(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let pack = &self.wallpaper_pack;
        let installed = pack.installed_count;
        let total = pack.total_count;
        let complete = pack.complete;
        let busy = self.wallpaper_busy;
        let pick_busy = self.wallpaper_pick_busy;
        let locked = self.onboarding_locked();
        let custom_count = self.custom_images.len();
        let source_official = self.settings.wallpaper_source == "official";
        let source_custom = self.settings.wallpaper_source == "custom";
        let auto_rotate = self.settings.auto_rotate;
        let current_key = self.settings.wallpaper.clone();
        let custom_path = self.settings.custom_wallpaper_path.clone();
        let fetch_label = if busy {
            "正在拉取壁纸包…".to_string()
        } else if complete {
            "壁纸包已完整".to_string()
        } else if installed > 0 {
            format!("继续拉取（{installed}/{total}）")
        } else if total > 0 {
            format!("下载官方壁纸包 · {}", format_bytes(pack.total_bytes))
        } else {
            "下载官方壁纸包".to_string()
        };
        let fetch_disabled = locked || busy || pick_busy || total == 0 || complete;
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

        let official: Vec<(String, String, PathBuf)> =
            match ops::installed_wallpaper_pack_items(&self.wallpaper_pack) {
                Some(items) => items
                    .into_iter()
                    .map(|item| {
                        (
                            format!("pack:{}", item.id),
                            item.title.clone(),
                            item.path.clone(),
                        )
                    })
                    .collect(),
                None => self
                    .builtin_wallpapers
                    .iter()
                    .map(|wallpaper| {
                        (
                            wallpaper.key.clone(),
                            wallpaper.title.clone(),
                            wallpaper.path.clone(),
                        )
                    })
                    .collect(),
            };
        let official_cards: Vec<_> = official
            .into_iter()
            .enumerate()
            .map(|(index, (key, title, path))| {
                let selected =
                    source_official && !auto_rotate && current_key.as_deref() == Some(key.as_str());
                let click_key = key.clone();
                div()
                    .id(("onboarding-wp-official", index))
                    .w(px(118.))
                    .rounded(px(14.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border_soft })
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .when(!locked, |card| {
                        card.cursor_pointer()
                            .hover(move |style| style.bg(t.row_hover))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_fixed_wallpaper(&click_key, cx);
                            }))
                    })
                    .when(locked, |card| card.opacity(0.6))
                    .child(
                        img(path)
                            .w_full()
                            .h(px(60.))
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected { t.accent } else { t.text_secondary })
                            .text_ellipsis()
                            .child(title),
                    )
            })
            .collect();

        let custom_cards: Vec<_> = self
            .custom_images
            .clone()
            .into_iter()
            .enumerate()
            .map(|(index, image)| {
                let key = format!("custom:{}", image.path.display());
                let selected =
                    source_custom && !auto_rotate && current_key.as_deref() == Some(key.as_str());
                let path = image.path.clone();
                div()
                    .id(("onboarding-wp-custom", index))
                    .w(px(118.))
                    .rounded(px(14.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border_soft })
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .when(!locked, |card| {
                        card.cursor_pointer()
                            .hover(move |style| style.bg(t.row_hover))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_custom_fixed_wallpaper(&path, cx);
                            }))
                    })
                    .when(locked, |card| card.opacity(0.6))
                    .child(
                        img(image.path)
                            .w_full()
                            .h(px(60.))
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if selected { t.accent } else { t.text_secondary })
                            .text_ellipsis()
                            .child(image.name),
                    )
            })
            .collect();

        let custom_summary = if let Some(path) = custom_path {
            if custom_count > 0 {
                format!("已选择 {custom_count} 张本地图片：{path}")
            } else {
                format!("自定义路径：{path}")
            }
        } else {
            "还没有自定义背景；只读取所选目录第一层的图片，不改动原文件。".to_string()
        };

        let mut section = div()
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
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child("官方壁纸包"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .child(if total > 0 {
                                format!("{installed} / {total} 张")
                            } else {
                                "读取中…".to_string()
                            }),
                    ),
            )
            .child(paragraph(
                t,
                "选择官方壁纸、下载官方壁纸包，或使用本地图片作为启动台背景；之后可在「壁纸与背景设置」中继续调整轮播。",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-fetch",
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
                            "onboarding-wp-cancel",
                            "取消下载",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_cancel(cx);
                            }),
                        ))
                    }),
            );
        if let Some(progress) = progress_view.as_ref() {
            section = section
                .child(progress_bar(
                    t,
                    Some(progress),
                    self.wave_phase,
                    self.progress_style(),
                    self.wave_motion_allowed(),
                    true,
                    true,
                ))
                .child(hint(t, progress.label.clone()));
        }
        section = section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(official_cards),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-default-rotation",
                        "保持默认轮播",
                        if source_official && auto_rotate {
                            ButtonKind::Filled
                        } else {
                            ButtonKind::Outline
                        },
                        t,
                        locked,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.onboarding_default_rotation(cx);
                        }),
                    )),
            )
            .child(hline(t))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("自定义壁纸"),
            )
            .child(hint(t, custom_summary))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-pick-dir",
                        "选择本地目录…",
                        ButtonKind::Outline,
                        t,
                        locked || busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_wallpaper_picker("directory", cx);
                        }),
                    ))
                    .child(small_button(
                        "onboarding-wp-pick-file",
                        "选择单张图片…",
                        ButtonKind::Outline,
                        t,
                        locked || busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_wallpaper_picker("file", cx);
                        }),
                    ))
                    .when(custom_count > 0, |row| {
                        row.child(small_button(
                            "onboarding-wp-custom-rotation",
                            "使用自定义轮播",
                            if source_custom && auto_rotate {
                                ButtonKind::Filled
                            } else {
                                ButtonKind::Outline
                            },
                            t,
                            locked || busy,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.onboarding_custom_rotation(cx);
                            }),
                        ))
                    }),
            );
        if custom_count > 0 {
            section = section.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(custom_cards),
            );
        }
        let custom_theme = self.settings.theme_mode == "custom";
        let current_theme_rgb =
            parse_hex_color(&self.settings.theme_color).unwrap_or([0x7F, 0xE0, 0xE6]);
        let current_theme_hex = self.settings.theme_color.clone();
        let theme_presets: [([u8; 3], &str); 8] = [
            ([0x7F, 0xE0, 0xE6], "#7FE0E6"),
            ([0x8E, 0xD2, 0xFF], "#8ED2FF"),
            ([0x9D, 0xB7, 0xFF], "#9DB7FF"),
            ([0xC6, 0xA7, 0xFF], "#C6A7FF"),
            ([0xFF, 0x9E, 0xC4], "#FF9EC4"),
            ([0xFF, 0xB8, 0x6B], "#FFB86B"),
            ([0x9D, 0xDF, 0xA0], "#9DDFA0"),
            ([0xF2, 0xD3, 0x6B], "#F2D36B"),
        ];
        let theme_presets: Vec<_> = theme_presets
            .into_iter()
            .enumerate()
            .map(|(index, (rgb, _hex))| {
                let selected = custom_theme && current_theme_rgb == rgb;
                div()
                    .id(("onboarding-theme-preset", index))
                    .size(px(30.))
                    .rounded_full()
                    .bg(rgb_hsla(rgb))
                    .border_2()
                    .border_color(if selected { t.text } else { t.border })
                    .when(!locked, |swatch| {
                        swatch
                            .cursor_pointer()
                            .hover(move |style| style.opacity(0.86))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.apply_theme_color(rgb, cx);
                            }))
                    })
                    .when(locked, |swatch| swatch.opacity(0.6))
            })
            .collect();
        section = section
            .child(hline(t))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("主题色"),
            )
            .child(paragraph(
                t,
                "默认跟随当前壁纸取色，也可以选择预设主题色覆盖整组配色；之后可在「设置 · 外观」中继续调整。",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(segmented_option(
                        "onboarding-theme-wallpaper",
                        "跟随壁纸",
                        !custom_theme,
                        t,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if locked {
                                return;
                            }
                            this.settings.theme_mode = "wallpaper".into();
                            match this.settings.save() {
                                Ok(()) => this.notify_ok("主题色将跟随壁纸"),
                                Err(error) => this.notify_error(error),
                            }
                            cx.notify();
                        }),
                    ))
                    .child(segmented_option(
                        "onboarding-theme-custom",
                        "自定义",
                        custom_theme,
                        t,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if locked {
                                return;
                            }
                            this.settings.theme_mode = "custom".into();
                            match this.settings.save() {
                                Ok(()) => this.notify_ok("已切换到自定义主题色"),
                                Err(error) => this.notify_error(error),
                            }
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .children(theme_presets),
            )
            .child(hint(
                t,
                format!(
                    "当前主题色：{}（{}）",
                    current_theme_hex,
                    if custom_theme { "自定义" } else { "跟随壁纸" }
                ),
            ));
        section.into_any_element()
    }
}
