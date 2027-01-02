use super::*;

impl LauncherView {
    pub(crate) fn render_settings(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            (SettingsTab::Appearance, "外观", AppIcon::Moon),
            (SettingsTab::Runtime, "启动环境", AppIcon::Terminal),
            (SettingsTab::Kurobbs, "库街区", AppIcon::Star),
            (SettingsTab::Maintenance, "维护", AppIcon::HardDrive),
            (SettingsTab::Config, "ww-manager", AppIcon::ToolSliders),
            (SettingsTab::About, "关于", AppIcon::Info),
        ];
        let show_bind_banner = self.settings_tab != SettingsTab::Kurobbs
            && !self
                .kurobbs_login
                .config
                .as_ref()
                .is_some_and(|config| config.has_token());
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                card(t)
                    .p(px(8.))
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(
                        tabs.into_iter()
                            .enumerate()
                            .map(|(index, (tab, label, glyph))| {
                                let active = self.settings_tab == tab;
                                div()
                                    .id(("settings-nav", index))
                                    .rounded(px(13.))
                                    .px(px(12.))
                                    .py(px(8.))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .when(active, |row| row.bg(t.primary_container))
                                    .when(!active, |row| {
                                        row.hover(move |style| style.bg(t.row_hover))
                                    })
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.select_settings_tab(tab, cx);
                                    }))
                                    .child(icon(
                                        glyph,
                                        15.,
                                        if active { t.accent } else { t.text_muted },
                                    ))
                                    .child(
                                        div()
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
            .when(show_bind_banner, |view| {
                view.child(self.render_kurobbs_bind_banner(t, cx))
            })
            .child(self.render_settings_tab_content(t, cx))
    }

    pub(super) fn render_settings_tab_content(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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

    pub(super) fn render_settings_tab(
        &self,
        tab: SettingsTab,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::Appearance => self.render_appearance_settings(t, cx).into_any_element(),
            SettingsTab::Runtime => self.render_runtime_settings(t, cx).into_any_element(),
            SettingsTab::Kurobbs => self.render_kurobbs_login_settings(t, cx).into_any_element(),
            SettingsTab::Maintenance => self.render_maintenance_settings(t, cx).into_any_element(),
            SettingsTab::Config => self.render_ww_config(t, cx).into_any_element(),
            SettingsTab::About => self.render_about_settings(t, cx).into_any_element(),
        }
    }

    pub(super) fn render_bezier_editor(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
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
                    .hover(move |style| style.bg(t.row_hover).border_color(t.accent_hover))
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
}
