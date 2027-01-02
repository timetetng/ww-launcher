use super::*;

impl LauncherView {
    pub(crate) fn render_appearance_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current_wallpaper = self.wallpapers.get(self.current);
        let wallpaper_title = current_wallpaper
            .map(|wallpaper| wallpaper.title.clone())
            .unwrap_or_default();
        let wallpaper_subtitle = current_wallpaper
            .map(|wallpaper| wallpaper.subtitle.clone())
            .unwrap_or_default();
        let wallpaper_swatch = current_wallpaper
            .map(|wallpaper| wallpaper.palette.accent)
            .unwrap_or(t.accent);
        let wallpaper_summary =
            if self.settings.wallpaper_source == "custom" && !self.custom_images.is_empty() {
                format!("自定义背景 · {} 张", self.custom_images.len())
            } else if self.wallpaper_pack.installed_count > 0 {
                format!(
                    "官方壁纸包 · {}/{} 张",
                    self.wallpaper_pack.installed_count, self.wallpaper_pack.total_count
                )
            } else {
                "原创默认壁纸 · 3 张".to_string()
            };
        let rotate_options = [10u64, 15, 30, 60];
        let curve_options = [
            ("jelly", "果冻弹簧"),
            ("custom", "自定义贝塞尔"),
            ("bezier-out", "贝塞尔缓出"),
            ("bezier-in-out", "贝塞尔缓入缓出"),
            ("bezier-in", "贝塞尔缓入"),
            ("linear", "线性"),
        ];
        let brightness = self.settings.background_brightness;
        let blur = self.slider_blur.read(cx).value().start().round() as u8;
        let glass = self.settings.glass_opacity;
        let speed = self.settings.tab_animation_speed;
        let theme_presets = [
            ("#7FE0E6", [0x7F, 0xE0, 0xE6]),
            ("#8ED2FF", [0x8E, 0xD2, 0xFF]),
            ("#9DB7FF", [0x9D, 0xB7, 0xFF]),
            ("#C6A7FF", [0xC6, 0xA7, 0xFF]),
            ("#FF9EC4", [0xFF, 0x9E, 0xC4]),
            ("#FFB86B", [0xFF, 0xB8, 0x6B]),
            ("#9DDFA0", [0x9D, 0xDF, 0xA0]),
            ("#F2D36B", [0xF2, 0xD3, 0x6B]),
        ];
        let custom_theme = self.settings.theme_mode == "custom";
        let current_theme_rgb =
            parse_hex_color(&self.settings.theme_color).unwrap_or([0x7F, 0xE0, 0xE6]);

        div()
            .flex()
            .flex_row()
            .gap(px(16.))
            .items_start()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(
                                t,
                                "主题色",
                                "跟随壁纸调色板，或使用自定义主题色覆盖整组配色",
                            ))
                            .child(setting_row(
                                t,
                                "取色方式",
                                "壁纸取色会随壁纸与自动轮换实时变化",
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(segmented_option(
                                        "theme-wallpaper",
                                        "跟随壁纸",
                                        !custom_theme,
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.theme_mode = "wallpaper".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    ))
                                    .child(segmented_option(
                                        "theme-custom",
                                        "自定义",
                                        custom_theme,
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.theme_mode = "custom".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    )),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .children(theme_presets.iter().enumerate().map(
                                        |(index, (hex, rgb))| {
                                            let selected = custom_theme
                                                && parse_hex_color(hex)
                                                    .is_some_and(|value| value == *rgb);
                                            let color = rgb_hsla(*rgb);
                                            let rgb = *rgb;
                                            div()
                                                .id(("theme-preset", index))
                                                .size(px(32.))
                                                .rounded_full()
                                                .bg(color)
                                                .border_2()
                                                .border_color(if selected {
                                                    t.text
                                                } else {
                                                    t.border
                                                })
                                                .cursor_pointer()
                                                .hover(move |style| {
                                                    style.border_color(t.accent)
                                                })
                                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                    this.apply_theme_color(rgb, cx);
                                                }))
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .size(px(22.))
                                                    .rounded(px(7.))
                                                    .bg(rgb_hsla(current_theme_rgb))
                                                    .border_1()
                                                    .border_color(t.border),
                                            )
                                            .child(
                                                div()
                                                    .font_family(crate::app::data_font())
                                                    .text_size(px(12.))
                                                    .text_color(t.text_secondary)
                                                    .child(self.settings.theme_color.clone()),
                                            ),
                                    )
                                    .child(small_button(
                                        "theme-color-edit",
                                        "输入十六进制颜色",
                                        ButtonKind::Outline,
                                        t,
                                        false,
                                        cx.listener(|this, _: &ClickEvent, window, cx| {
                                            this.open_theme_color_editor(window, cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(
                                t,
                                "字体",
                                "从系统已安装字体中选择界面字体与等宽数据字体",
                            ))
                            .child(setting_row(
                                t,
                                "界面字体",
                                "标题、正文与按钮统一使用",
                                small_button(
                                    "font-ui",
                                    self.settings.ui_font.clone(),
                                    ButtonKind::Outline,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.open_font_picker(FontTarget::Ui, window, cx);
                                    }),
                                ),
                            ))
                            .child(setting_row(
                                t,
                                "等宽数据字体",
                                "版本号、日志与进度数据使用",
                                small_button(
                                    "font-data",
                                    self.settings.data_font.clone(),
                                    ButtonKind::Outline,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.open_font_picker(FontTarget::Data, window, cx);
                                    }),
                                ),
                            )),
                    )
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(
                                t,
                                "背景与毛玻璃",
                                "调节壁纸亮度、预模糊强度与卡片透明度",
                            ))
                            .child(setting_row(
                                t,
                                "背景亮度",
                                "越高壁纸越亮，降低会压暗背景",
                                slider_control(
                                    t,
                                    &self.slider_brightness,
                                    format!("{brightness}%"),
                                ),
                            ))
                            .child(setting_row(
                                t,
                                "背景模糊",
                                "仅对设置等非首页界面生效，首页与统计页保持清晰；模糊图会缓存",
                                slider_control(t, &self.slider_blur, format!("{blur}")),
                            ))
                            .child(setting_row(
                                t,
                                "毛玻璃透明度",
                                "影响卡片、面板、导航与输入框的底色浓度",
                                slider_control(t, &self.slider_glass, format!("{glass}%")),
                            )),
                    )
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(
                                t,
                                "动效与进度条",
                                "页面切换、进度条样式与低功耗选项",
                            ))
                            .child(setting_row(
                                t,
                                "进度条样式",
                                "水波使用圆角波浪线，已播放段与剩余轨道之间留出缺口",
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(segmented_option(
                                        "progress-style-material",
                                        "M3 波浪条",
                                        self.settings.progress_style == "material",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.progress_style = "material".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    ))
                                    .child(segmented_option(
                                        "progress-style-water",
                                        "水波",
                                        self.settings.progress_style == "water",
                                        t,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.settings.progress_style = "water".into();
                                            let _ = this.settings.save();
                                            cx.notify();
                                        }),
                                    )),
                            ))
                            .child(setting_row(
                                t,
                                "页面切换动画",
                                "切换页面与设置分类时按所选曲线进出",
                                toggle_switch(
                                    "toggle-tab-anib",
                                    self.settings.tab_animation,
                                    t,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.set_setting(cx, |settings| {
                                            settings.tab_animation = !settings.tab_animation;
                                        });
                                    }),
                                ),
                            ))
                            .child(setting_row(
                                t,
                                "动画曲线",
                                "果冻弹簧或 cubic-bezier 缓动曲线",
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_end()
                                    .gap(px(4.))
                                    .children(curve_options.into_iter().map(
                                        |(key, label)| {
                                            let value = self.settings.tab_animation_curve == key;
                                            segmented_option(
                                                format!("anim-curve-{key}"),
                                                label,
                                                value,
                                                t,
                                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                    this.settings.tab_animation_curve = key.into();
                                                    let _ = this.settings.save();
                                                    cx.notify();
                                                }),
                                            )
                                        },
                                    )),
                            ))
                            .child(self.render_bezier_editor(t, cx))
                            .child(setting_row(
                                t,
                                "播放速率",
                                "调整页面与设置分类切换动画的播放速度",
                                slider_control(t, &self.slider_speed, format!("{speed}%")),
                            ))
                            .child(setting_row(
                                t,
                                "进度条动画",
                                "关闭后保持静态形状，进度、速度与百分比仍会更新",
                                toggle_switch(
                                    "toggle-wave",
                                    self.settings.wave_motion,
                                    t,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.settings.wave_motion = !this.settings.wave_motion;
                                        let _ = this.settings.save();
                                        cx.notify();
                                    }),
                                ),
                            ))
                            .child(setting_row(
                                t,
                                "减少动效",
                                "同时关闭页面切换、进度条与壁纸过渡动画",
                                toggle_switch(
                                    "toggle-motion",
                                    self.settings.reduce_motion,
                                    t,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.settings.reduce_motion = !this.settings.reduce_motion;
                                        let _ = this.settings.save();
                                        cx.notify();
                                    }),
                                ),
                            )),
                    ),
            )
            .child(
                div()
                    .w(px(300.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        card(t)
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(section_title(t, "壁纸", "官方壁纸包与自定义本地图片"))
                            .child(
                                soft_card(t)
                                    .px(px(12.))
                                    .py(px(10.))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(
                                        div()
                                            .size(px(28.))
                                            .rounded(px(9.))
                                            .bg(wallpaper_swatch)
                                            .border_1()
                                            .border_color(t.border),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.))
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(t.text)
                                                    .text_ellipsis()
                                                    .child(wallpaper_title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(10.5))
                                                    .text_color(t.text_muted)
                                                    .text_ellipsis()
                                                    .child(wallpaper_subtitle),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_muted)
                                    .child(wallpaper_summary),
                            )
                            .child(small_button(
                                "open-wallpaper-manager",
                                "获取壁纸 / 自定义本地图片",
                                ButtonKind::Tonal,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.open_wallpaper_manager(cx);
                                }),
                            ))
                            .child(hline(t))
                            .child(setting_row(
                                t,
                                "自动轮换壁纸",
                                "空闲时按固定间隔切换，并同步提取主题配色",
                                toggle_switch(
                                    "toggle-rotate",
                                    self.settings.auto_rotate,
                                    t,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.settings.auto_rotate = !this.settings.auto_rotate;
                                        this.idle_secs = 0;
                                        let _ = this.settings.save();
                                        cx.notify();
                                    }),
                                ),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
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
                                                    format!("rotate-sec-{secs}"),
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
                            ),
                    )
                    .child(
                        card(t)
                            .p(px(18.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_muted)
                                    .child("外观提示"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(17.))
                                    .text_color(t.text_faint)
                                    .child("背景模糊仅作用于设置等界面，首页与统计页保持清晰；首次切换档位时可能需要生成缓存，主题色与毛玻璃均即时生效。"),
                            ),
                    ),
            )
    }

    pub(crate) fn render_tier_popover(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("tier-popover")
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
                motion::page_enter_animation(
                    &self.settings.tab_animation_curve,
                    self.settings.tab_animation_bezier,
                    self.settings.tab_animation_speed,
                ),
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
                    .map(|(index, (key, name, size))| {
                        let resource = self.resources.as_ref().and_then(|rows| {
                            rows.iter().find(|row| row.tier.eq_ignore_ascii_case(key))
                        });
                        let active = resource.is_some_and(|row| row.active)
                            || self
                                .status
                                .as_ref()
                                .and_then(|status| status.active_tier.as_deref())
                                .is_some_and(|tier| tier.eq_ignore_ascii_case(key));
                        let installed = resource.is_some_and(|row| row.installed());
                        let state_text = resource.map(|row| row.state_label()).unwrap_or("未读取");
                        let tier_key = (*key).to_string();
                        soft_card(t)
                            .id(("tier-option", index))
                            .px(px(12.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .when(active, |row| row.bg(t.selected))
                            .cursor_pointer()
                            .hover(move |style| {
                                style
                                    .bg(if active { t.selected } else { t.chip_hover })
                                    .border_color(t.accent.opacity(0.55))
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.tier_open = false;
                                if active {
                                    cx.notify();
                                    return;
                                }
                                if !this.effective_path().is_some() {
                                    this.notify_error("请先在设置或安装引导中选择游戏目录");
                                } else if installed {
                                    this.use_tier(&tier_key, cx);
                                } else if this.resources.is_none() {
                                    this.refresh_resources(cx);
                                    this.notify_error("正在读取画质资源，请稍后重试");
                                } else {
                                    this.ask_install_tier(&tier_key, cx);
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(44.))
                                    .h(px(44.))
                                    .rounded(px(13.))
                                    .bg(if active {
                                        t.primary_container
                                    } else {
                                        t.secondary_container
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if active {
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
                                            .child(format!("{key} · {name}")),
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
                                    .border_color(if active { t.accent } else { t.border })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(active, |dot| {
                                        dot.child(div().size(px(9.)).rounded_full().bg(t.accent))
                                    }),
                            )
                    }),
            )
    }
}
