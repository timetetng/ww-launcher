use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, AnyElement, ClickEvent, ElementId, Entity, FontWeight, Hsla, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, div, point, px, rgba,
};

use crate::app::{FontTarget, LauncherView, MetaField, Page, SettingsTab};
use crate::components::{
    ButtonKind, card, hline, icon_button, icon_text_button, paint_polyline, section_title,
    segmented_option, small_button, soft_card, tag, toggle_switch,
};
use crate::icons::{AppIcon, icon};
use crate::model::settings_path;
use crate::motion;
use crate::theme::{Palette, parse_hex_color};

const BEZIER_CHART: f32 = 220.0;
const BEZIER_PAD: f32 = 14.0;
const BEZIER_Y_MIN: f32 = -1.0;
const BEZIER_Y_MAX: f32 = 2.0;

const TIER_META: [(&str, &str, &str); 3] = [
    ("SD", "流畅", "预计 26.4 GB"),
    ("HD", "高清", "预计 42.8 GB"),
    ("UHD", "极致", "预计 68.2 GB"),
];

fn rgb_hsla(rgb: [u8; 3]) -> Hsla {
    Hsla::from(rgba(
        ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | 0xFF,
    ))
}

fn bezier_chart_point(x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
    let inner_w = (width - 2.0 * BEZIER_PAD).max(1.0);
    let inner_h = (height - 2.0 * BEZIER_PAD).max(1.0);
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(BEZIER_Y_MIN, BEZIER_Y_MAX);
    let px = BEZIER_PAD + x * inner_w;
    let py = BEZIER_PAD + (1.0 - (y - BEZIER_Y_MIN) / (BEZIER_Y_MAX - BEZIER_Y_MIN)) * inner_h;
    (px, py)
}

fn bezier_values_at(local_x: f32, local_y: f32, width: f32, height: f32) -> (f32, f32) {
    let inner_w = (width - 2.0 * BEZIER_PAD).max(1.0);
    let inner_h = (height - 2.0 * BEZIER_PAD).max(1.0);
    let x = ((local_x - BEZIER_PAD) / inner_w).clamp(0.0, 1.0);
    let ratio = (1.0 - (local_y - BEZIER_PAD) / inner_h).clamp(0.0, 1.0);
    let y = BEZIER_Y_MIN + ratio * (BEZIER_Y_MAX - BEZIER_Y_MIN);
    (x, y.clamp(BEZIER_Y_MIN, BEZIER_Y_MAX))
}

fn bezier_handle_positions(points: [f32; 4]) -> [(f32, f32); 2] {
    [
        bezier_chart_point(points[0], points[1], BEZIER_CHART, BEZIER_CHART),
        bezier_chart_point(points[2], points[3], BEZIER_CHART, BEZIER_CHART),
    ]
}

fn slider_control(t: Palette, state: &Entity<SliderState>, value_text: String) -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(10.))
        .child(div().w(px(220.)).child(Slider::new(state)))
        .child(
            div()
                .w(px(52.))
                .text_size(px(11.5))
                .font_family(crate::app::data_font())
                .text_color(t.text_secondary)
                .child(value_text),
        )
}

fn setting_row(
    t: Palette,
    title: &'static str,
    hint: &'static str,
    control: impl IntoElement,
) -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(px(16.))
        .child(
            div()
                .flex_1()
                .min_w(px(180.))
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.text_muted)
                        .child(hint),
                ),
        )
        .child(control)
}

impl LauncherView {
    pub(crate) fn render_settings(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            (SettingsTab::Appearance, "外观", AppIcon::Moon),
            (SettingsTab::Runtime, "启动环境", AppIcon::Terminal),
            (SettingsTab::Maintenance, "维护", AppIcon::HardDrive),
            (SettingsTab::Config, "ww-manager", AppIcon::ToolSliders),
            (SettingsTab::About, "关于", AppIcon::Info),
        ];
        div()
            .flex()
            .flex_row()
            .gap(px(16.))
            .items_start()
            .child(
                card(t)
                    .w(px(210.))
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(
                        tabs.into_iter()
                            .enumerate()
                            .map(|(index, (tab, label, glyph))| {
                                let active = self.settings_tab == tab;
                                div()
                                    .id(("settings-nav", index))
                                    .rounded(px(14.))
                                    .px(px(10.))
                                    .py(px(10.))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.))
                                    .cursor_pointer()
                                    .when(active, |row| row.bg(t.primary_container))
                                    .when(!active, |row| {
                                        row.hover(move |style| style.bg(t.row_hover))
                                    })
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.select_settings_tab(tab, cx);
                                    }))
                                    .child(
                                        div()
                                            .size(px(30.))
                                            .rounded(px(10.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(if active {
                                                t.secondary_container
                                            } else {
                                                t.surface_dim
                                            })
                                            .child(icon(
                                                glyph,
                                                15.,
                                                if active { t.accent } else { t.text_muted },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(if active {
                                                t.on_primary_container
                                            } else {
                                                t.text
                                            })
                                            .child(label),
                                    )
                            }),
                    ),
            )
            .child(self.render_settings_tab_content(t, cx))
    }

    fn render_settings_tab_content(&self, t: Palette, cx: &mut Context<Self>) -> AnyElement {
        let animate = self.settings.tab_animation && !self.settings.reduce_motion;
        let current = self.render_settings_tab(self.settings_tab, t, cx);
        let seq = self.settings_tab_anim_seq;
        let mut stack = div().relative().w_full();
        if let Some(previous) = self
            .previous_settings_tab
            .filter(|previous| *previous != self.settings_tab)
        {
            stack = stack.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .child(self.render_settings_tab(previous, t, cx))
                    .with_animation(
                        ElementId::named_usize("settings-tab-exit", seq as usize),
                        motion::page_exit_animation(
                            &self.settings.tab_animation_curve,
                            self.settings.tab_animation_bezier,
                            self.settings.tab_animation_speed,
                        ),
                        |el, delta| {
                            el.opacity(motion::exit_alpha(delta))
                                .top(motion::exit_offset(delta, 14.0))
                        },
                    ),
            );
        }
        let incoming = div()
            .relative()
            .w_full()
            .block_mouse_except_scroll()
            .child(current)
            .with_animation(
                ElementId::named_usize(
                    "settings-tab-enter",
                    (seq as usize) * 8 + self.settings_tab as usize,
                ),
                motion::page_enter_animation(
                    &self.settings.tab_animation_curve,
                    self.settings.tab_animation_bezier,
                    self.settings.tab_animation_speed,
                ),
                move |el, delta| {
                    if animate {
                        el.opacity(motion::enter_alpha(delta))
                            .top(motion::enter_offset(delta, 16.0))
                            .left(motion::enter_offset(delta, 16.0))
                    } else {
                        el
                    }
                },
            );
        stack.child(incoming).into_any_element()
    }

    fn render_bezier_editor(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let points = motion::curve_points(
            &self.settings.tab_animation_curve,
            self.settings.tab_animation_bezier,
        );
        let handle_points = bezier_handle_positions(points);
        let accent = t.accent;
        let grid_color = t.border_soft;
        let rect_store = self.bezier_chart_rect.clone();
        let chart = gpui_kit::canvas(
            move |bounds, _, _| {
                rect_store.set((
                    bounds.origin.x.as_f32(),
                    bounds.origin.y.as_f32(),
                    bounds.size.width.as_f32(),
                    bounds.size.height.as_f32(),
                ));
            },
            move |bounds, _, window, _| {
                let width = bounds.size.width.as_f32();
                let height = bounds.size.height.as_f32();
                if width <= 0.0 || height <= 0.0 {
                    return;
                }
                let origin = bounds.origin;
                let map = |x: f32, y: f32| {
                    let (mx, my) = bezier_chart_point(x, y, width, height);
                    point(origin.x + px(mx), origin.y + px(my))
                };
                for index in 0..=4 {
                    let value = index as f32 / 4.0;
                    paint_polyline(
                        &[map(value, 0.0), map(value, 1.0)],
                        1.0,
                        grid_color.opacity(0.55),
                        window,
                    );
                }
                for index in 0..=6 {
                    let value = BEZIER_Y_MIN + index as f32 * 0.5;
                    let emphasis = if (value - 0.0).abs() < 0.01 || (value - 1.0).abs() < 0.01 {
                        0.9
                    } else {
                        0.4
                    };
                    paint_polyline(
                        &[map(0.0, value), map(1.0, value)],
                        1.0,
                        grid_color.opacity(emphasis),
                        window,
                    );
                }
                paint_polyline(
                    &[map(0.0, 0.0), map(points[0], points[1])],
                    1.4,
                    accent.opacity(0.45),
                    window,
                );
                paint_polyline(
                    &[map(1.0, 1.0), map(points[2], points[3])],
                    1.4,
                    accent.opacity(0.45),
                    window,
                );
                let mut curve = Vec::with_capacity(81);
                for index in 0..=80 {
                    let tt = index as f32 / 80.0;
                    let u = 1.0 - tt;
                    let x =
                        3.0 * u * u * tt * points[0] + 3.0 * u * tt * tt * points[2] + tt * tt * tt;
                    let y =
                        3.0 * u * u * tt * points[1] + 3.0 * u * tt * tt * points[3] + tt * tt * tt;
                    curve.push(map(x, y));
                }
                paint_polyline(&curve, 3.0, accent, window);
            },
        )
        .size_full();
        let chart = div()
            .id("bezier-chart")
            .relative()
            .size(px(BEZIER_CHART))
            .rounded(px(18.))
            .bg(t.input)
            .border_1()
            .border_color(t.border_soft)
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.bezier_drag.is_none() {
                    return;
                }
                if event.pressed_button != Some(MouseButton::Left) {
                    this.bezier_drag = None;
                    let _ = this.settings.save();
                    cx.notify();
                    return;
                }
                let (ox, oy, width, height) = this.bezier_chart_rect.get();
                if width <= 2.0 * BEZIER_PAD || height <= 2.0 * BEZIER_PAD {
                    return;
                }
                let (x, y) = bezier_values_at(
                    event.position.x.as_f32() - ox,
                    event.position.y.as_f32() - oy,
                    width,
                    height,
                );
                if let Some(index) = this.bezier_drag {
                    let offset = if index == 0 { 0 } else { 2 };
                    this.settings.tab_animation_bezier[offset] = x;
                    this.settings.tab_animation_bezier[offset + 1] = y;
                    this.settings.tab_animation_curve = "custom".into();
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.bezier_drag.take().is_some() {
                        let _ = this.settings.save();
                        cx.notify();
                    }
                }),
            )
            .child(chart);
        let handles = handle_points
            .into_iter()
            .enumerate()
            .map(|(index, (hx, hy))| {
                div()
                    .id(("bezier-handle", index))
                    .absolute()
                    .left(px(hx - 6.0))
                    .top(px(hy - 6.0))
                    .size(px(12.0))
                    .rounded(px(3.0))
                    .bg(t.input)
                    .border_2()
                    .border_color(t.accent)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            let current = motion::curve_points(
                                &this.settings.tab_animation_curve,
                                this.settings.tab_animation_bezier,
                            );
                            this.settings.tab_animation_bezier = current;
                            this.settings.tab_animation_curve = "custom".into();
                            this.bezier_drag = Some(index);
                            cx.notify();
                        }),
                    )
            });
        let values = format!(
            "{:.2}, {:.2}, {:.2}, {:.2}",
            points[0], points[1], points[2], points[3]
        );
        div()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(18.))
            .child(chart.children(handles))
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child("cubic-bezier"),
                    )
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(12.5))
                            .text_color(t.text_secondary)
                            .child(values),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(t.text_faint)
                            .child("拖动方形控制点调整曲线；其余选项会立即切换到自定义贝塞尔"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(8.))
                            .child(small_button(
                                "bezier-flip",
                                "翻转曲线",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    let p = motion::curve_points(
                                        &this.settings.tab_animation_curve,
                                        this.settings.tab_animation_bezier,
                                    );
                                    this.settings.tab_animation_curve = "custom".into();
                                    this.settings.tab_animation_bezier = [
                                        (1.0 - p[2]).clamp(0.0, 1.0),
                                        (1.0 - p[3]).clamp(-1.0, 2.0),
                                        (1.0 - p[0]).clamp(0.0, 1.0),
                                        (1.0 - p[1]).clamp(-1.0, 2.0),
                                    ];
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            ))
                            .child(small_button(
                                "bezier-reset",
                                "重置",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.tab_animation_curve = "custom".into();
                                    this.settings.tab_animation_bezier = [0.34, 1.56, 0.64, 1.0];
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            )),
                    ),
            )
    }

    fn render_settings_tab(
        &self,
        tab: SettingsTab,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::Appearance => self.render_appearance_settings(t, cx).into_any_element(),
            SettingsTab::Runtime => self.render_runtime_settings(t, cx).into_any_element(),
            SettingsTab::Maintenance => self.render_maintenance_settings(t, cx).into_any_element(),
            SettingsTab::Config => self.render_ww_config(t, cx).into_any_element(),
            SettingsTab::About => self.render_about_settings(t, cx).into_any_element(),
        }
    }

    pub(crate) fn runtime_meta_row(
        &self,
        t: Palette,
        id: &'static str,
        title: &'static str,
        hint: &'static str,
        field: MetaField,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let raw = field.value(&self.settings);
        let display = if raw.trim().is_empty() {
            "未设置".to_string()
        } else {
            raw
        };
        soft_card(t)
            .px(px(14.))
            .py(px(11.))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .child(hint),
                    )
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(11.))
                            .text_color(t.text_secondary)
                            .child(display),
                    ),
            )
            .child(small_button(
                id,
                "编辑",
                ButtonKind::Outline,
                t,
                false,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.open_meta_editor(field, window, cx);
                }),
            ))
    }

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
                                                .hover(move |style| style.opacity(0.86))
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
                                "对当前壁纸做高斯模糊并缓存，不增加实时滤镜开销",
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
                                    .child("背景模糊会生成缓存图片，首次切换档位时可能需要短暂等待；主题色与毛玻璃均即时生效。"),
                            ),
                    ),
            )
    }

    pub(crate) fn render_runtime_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let game_dir = self
            .effective_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                card(t)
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
                                    .font_family(crate::app::data_font())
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
                    .child(setting_row(
                        t,
                        "启动时打开",
                        "启动器打开后默认停留的页面",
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
                    )),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(
                        t,
                        "启动与运行环境",
                        "内建 dwproton 启动、自定义命令、画质与环境变量",
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-launch-command",
                        "自定义启动命令",
                        "留空使用内建 dwproton 启动",
                        MetaField::LaunchCommand,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-proton-version",
                        "dwproton 版本",
                        "具体版本号或 latest",
                        MetaField::ProtonVersion,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-proton-dir",
                        "dwproton 目录",
                        "可选：直接指定已解压的运行时目录",
                        MetaField::ProtonDir,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-prefix-path",
                        "Prefix 路径",
                        "可选：留空使用 $WW_LINUX_HOME/prefix",
                        MetaField::PrefixPath,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-resolution",
                        "分辨率",
                        "例如 1920x1080，留空由游戏决定",
                        MetaField::Resolution,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-extra-args",
                        "额外游戏参数",
                        "追加给游戏可执行文件的参数",
                        MetaField::ExtraArgs,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-env-vars",
                        "自定义环境变量",
                        "KEY=VALUE，可用换行或分号分隔多条",
                        MetaField::EnvVars,
                        cx,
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
                        "图形与性能",
                        "帧率、GameMode、Gamescope 与全屏参数",
                    ))
                    .child(setting_row(
                        t,
                        "帧率显示",
                        "使用 MangoHud，缺失时回退到 DXVK_HUD=fps",
                        toggle_switch(
                            "toggle-fps",
                            self.settings.fps_overlay,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.fps_overlay = !settings.fps_overlay;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "GameMode",
                        "通过 gamemoderun 调整 CPU 调度策略",
                        toggle_switch(
                            "toggle-gamemode",
                            self.settings.gamemode,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.gamemode = !settings.gamemode;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "Gamescope",
                        "使用 gamescope 封装全屏窗口（-W 1920 -H 1080 -f -F fsr）",
                        toggle_switch(
                            "toggle-gamescope",
                            self.settings.gamescope,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.gamescope = !settings.gamescope;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "全屏启动",
                        "向游戏追加 -fullscreen 参数",
                        toggle_switch(
                            "toggle-fullscreen",
                            self.settings.fullscreen,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.fullscreen = !settings.fullscreen;
                                });
                            }),
                        ),
                    )),
            )
    }

    pub(crate) fn render_maintenance_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let config_file = settings_path().display().to_string();
        let github_mirror = if self.settings.update_github_mirror.trim().is_empty() {
            "未设置（使用内置镜像）".to_string()
        } else {
            self.settings.update_github_mirror.clone()
        };
        let pypi_mirror = if self.settings.update_pypi_mirror.trim().is_empty() {
            "未设置（使用内置镜像）".to_string()
        } else {
            self.settings.update_pypi_mirror.clone()
        };
        div()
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
                        "更新渠道",
                        "启动器安装和更新托管 ww-manager 后端时使用的下载源",
                    ))
                    .child(setting_row(
                        t,
                        "渠道",
                        "自动：官方源优先，失败后回退镜像；仅官方：不使用镜像；仅镜像：只使用镜像源",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .child(segmented_option(
                                "update-channel-auto",
                                "自动",
                                self.settings.update_channel == "auto",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "auto".into();
                                    });
                                }),
                            ))
                            .child(segmented_option(
                                "update-channel-official",
                                "仅官方",
                                self.settings.update_channel == "official",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "official".into();
                                    });
                                }),
                            ))
                            .child(segmented_option(
                                "update-channel-mirror",
                                "仅镜像",
                                self.settings.update_channel == "mirror",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.set_setting(cx, |settings| {
                                        settings.update_channel = "mirror".into();
                                    });
                                }),
                            )),
                    ))
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("自定义 GitHub 代理前缀"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("用于 uv 发布包和 Python 解释器"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(11.))
                                            .text_color(t.text_secondary)
                                            .child(github_mirror),
                                    ),
                            )
                            .child(small_button(
                                "edit-update-github-mirror",
                                "编辑",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_update_mirror_editor(
                                        crate::app::UpdateMirrorField::Github,
                                        window,
                                        cx,
                                    );
                                }),
                            )),
                    )
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child("自定义 PyPI 索引"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("用于安装和更新 ww-manager 及其依赖"),
                                    )
                                    .child(
                                        div()
                                            .font_family(crate::app::data_font())
                                            .text_size(px(11.))
                                            .text_color(t.text_secondary)
                                            .child(pypi_mirror),
                                    ),
                            )
                            .child(small_button(
                                "edit-update-pypi-mirror",
                                "编辑",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.open_update_mirror_editor(
                                        crate::app::UpdateMirrorField::Pypi,
                                        window,
                                        cx,
                                    );
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(17.))
                            .text_color(t.text_faint)
                            .child("修改后立即写入应用设置。自定义项留空时使用内置镜像；环境变量 WW_LAUNCHER_UPDATE_CHANNEL、WW_LAUNCHER_GITHUB_MIRROR、WW_LAUNCHER_PYPI_MIRROR 可临时覆盖设置。"),
                    ),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(t, "本地存储", "配置与日志位置"))
                    .child(
                        div()
                            .font_family(crate::app::data_font())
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
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.reset_app_settings(window, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_faint)
                            .child("恢复默认只重置启动器外观与启动参数，不会清除游戏目录与已下载文件。"),
                    ),
            )
    }

    pub(crate) fn render_ww_config(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    .font_family(crate::app::data_font())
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
                            .font_family(crate::app::data_font())
                            .text_size(px(11.5))
                            .text_color(value_color)
                            .child(value),
                    )
            }))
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
