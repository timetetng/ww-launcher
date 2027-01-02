use gpui_kit::prelude::*;
use gpui_kit::{
    Hsla, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, StrokeOptions, Window, div, point, px,
    rgba,
};

use crate::app::{ProgressStyle, ProgressView};
use crate::icons::{AppIcon, icon};
use crate::theme::Palette;
use crate::ui_assets::IconProgress;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Filled,
    Tonal,
    Outline,
    Text,
    Danger,
}

fn button_hover(kind: ButtonKind, t: Palette) -> (Hsla, Hsla) {
    match kind {
        ButtonKind::Filled => (t.accent_hover, t.accent),
        ButtonKind::Tonal => (
            t.primary_container.blend(t.accent.opacity(0.22)),
            t.accent.opacity(0.62),
        ),
        ButtonKind::Outline => (t.row_hover, t.accent.opacity(0.6)),
        ButtonKind::Text => (t.row_hover, t.accent.opacity(0.4)),
        ButtonKind::Danger => (t.error_container.blend(t.error.opacity(0.22)), t.error),
    }
}

pub fn card(t: Palette) -> gpui_kit::Div {
    div()
        .rounded(px(24.))
        .bg(t.card_bg)
        .border_1()
        .border_color(t.border)
}

pub fn glass(t: Palette) -> gpui_kit::Div {
    div()
        .rounded(px(20.))
        .bg(t.glass_bg)
        .border_1()
        .border_color(t.border_soft)
}

pub fn soft_card(t: Palette) -> gpui_kit::Div {
    div()
        .rounded(px(18.))
        .bg(t.soft_bg)
        .border_1()
        .border_color(t.border_soft)
}

pub fn icon_button(
    id: impl Into<gpui_kit::ElementId>,
    kind: AppIcon,
    icon_size: f32,
    t: Palette,
    hover_bg: Hsla,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_click(on_click)
        .child(icon(kind, icon_size, t.text_secondary))
}

pub fn button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    kind: ButtonKind,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (bg, fg, border) = match kind {
        ButtonKind::Filled => (t.accent, t.on_accent, t.accent),
        ButtonKind::Tonal => (
            t.primary_container,
            t.on_primary_container,
            t.primary_container,
        ),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.text, t.border),
        ButtonKind::Text => (
            Hsla::from(rgba(0x00000000)),
            t.accent,
            Hsla::from(rgba(0x00000000)),
        ),
        ButtonKind::Danger => (t.error_container, t.on_error_container, t.error),
    };
    let (hover_bg, hover_border) = button_hover(kind, t);
    div()
        .id(id)
        .h(px(40.))
        .px(px(18.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .when(!disabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).border_color(hover_border))
                .on_click(on_click)
        })
        .when(disabled, |button| button.opacity(0.42))
        .child(
            div()
                .text_size(px(13.5))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(label.into()),
        )
}

pub fn small_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    kind: ButtonKind,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (bg, fg, border) = match kind {
        ButtonKind::Filled => (t.accent, t.on_accent, t.accent),
        ButtonKind::Tonal => (
            t.primary_container,
            t.on_primary_container,
            t.primary_container,
        ),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.text, t.border),
        ButtonKind::Text => (
            Hsla::from(rgba(0x00000000)),
            t.accent,
            Hsla::from(rgba(0x00000000)),
        ),
        ButtonKind::Danger => (t.error_container, t.on_error_container, t.error),
    };
    let (hover_bg, hover_border) = button_hover(kind, t);
    div()
        .id(id)
        .h(px(32.))
        .px(px(13.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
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
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(label.into()),
        )
}

pub fn icon_text_button(
    id: impl Into<gpui_kit::ElementId>,
    label: &'static str,
    kind_icon: AppIcon,
    button_kind: ButtonKind,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let fg = match button_kind {
        ButtonKind::Filled => t.on_accent,
        ButtonKind::Tonal => t.on_primary_container,
        ButtonKind::Danger => t.on_error_container,
        ButtonKind::Text => t.accent,
        ButtonKind::Outline => t.text,
    };
    let (bg, border) = match button_kind {
        ButtonKind::Filled => (t.accent, t.accent),
        ButtonKind::Tonal => (t.primary_container, t.primary_container),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.border),
        ButtonKind::Text => (Hsla::from(rgba(0x00000000)), Hsla::from(rgba(0x00000000))),
        ButtonKind::Danger => (t.error_container, t.error),
    };
    let (hover_bg, hover_border) = button_hover(button_kind, t);
    div()
        .id(id)
        .h(px(36.))
        .px(px(14.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(7.))
        .when(!disabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).border_color(hover_border))
                .on_click(on_click)
        })
        .when(disabled, |button| button.opacity(0.42))
        .child(icon(kind_icon, 14., fg))
        .child(
            div()
                .text_size(px(13.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(label),
        )
}

pub fn tag(_t: Palette, label: impl Into<gpui_kit::SharedString>, color: Hsla) -> gpui_kit::Div {
    div()
        .h(px(24.))
        .px(px(10.))
        .rounded_full()
        .bg(color.opacity(0.16))
        .border_1()
        .border_color(color.opacity(0.35))
        .flex()
        .items_center()
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(color)
                .child(label.into()),
        )
}

pub fn toggle_switch(
    id: &'static str,
    checked: bool,
    t: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .w(px(46.))
        .h(px(26.))
        .rounded_full()
        .bg(if checked {
            t.accent
        } else {
            t.secondary_container
        })
        .border_1()
        .border_color(if checked { t.accent } else { t.border })
        .flex()
        .flex_row()
        .items_center()
        .when(checked, |row| row.justify_end())
        .px(px(3.))
        .cursor_pointer()
        .hover(move |style| {
            let style = style.border_color(t.accent.opacity(0.6));
            if checked {
                style.bg(t.accent_hover)
            } else {
                style.bg(t.row_hover)
            }
        })
        .on_click(on_click)
        .child(div().size(px(18.)).rounded_full().bg(if checked {
            t.on_accent
        } else {
            t.text_muted
        }))
}

pub fn segmented_option(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    selected: bool,
    t: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(px(32.))
        .px(px(13.))
        .rounded_full()
        .bg(if selected {
            t.primary_container
        } else {
            Hsla::from(rgba(0x00000000))
        })
        .border_1()
        .border_color(if selected {
            t.selected_border
        } else {
            Hsla::from(rgba(0x00000000))
        })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| {
            style
                .bg(if selected {
                    t.primary_container.blend(t.accent.opacity(0.16))
                } else {
                    t.row_hover
                })
                .border_color(t.accent.opacity(0.55))
        })
        .on_click(on_click)
        .child(
            div()
                .text_size(px(12.5))
                .font_weight(if selected {
                    gpui_kit::FontWeight::SEMIBOLD
                } else {
                    gpui_kit::FontWeight::NORMAL
                })
                .text_color(if selected {
                    t.on_primary_container
                } else {
                    t.text_secondary
                })
                .child(label.into()),
        )
}

pub fn section_title(
    t: Palette,
    title: impl Into<gpui_kit::SharedString>,
    subtitle: impl Into<gpui_kit::SharedString>,
) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(21.))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(t.text)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(12.5))
                .text_color(t.text_muted)
                .child(subtitle.into()),
        )
}

pub fn progress_bar(
    t: Palette,
    progress: Option<&ProgressView>,
    phase: f32,
    style: ProgressStyle,
    animate: bool,
    compact: bool,
    show_label: bool,
) -> gpui_kit::Div {
    let label = progress
        .map(|progress| progress.label.clone())
        .unwrap_or_else(|| "准备就绪".into());
    let metrics = progress.map(progress_metrics).unwrap_or_default();
    let bar = progress_meter(t, progress, phase, style, animate, compact);
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(if compact { 4. } else { 7. }))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .when(show_label, |row| {
                    row.child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(if compact { 10.5 } else { 12. }))
                            .text_color(t.text_secondary)
                            .text_ellipsis()
                            .child(label),
                    )
                })
                .child(div().flex_1())
                .child(
                    div()
                        .flex_none()
                        .font_family(crate::app::data_font())
                        .text_size(px(if compact { 10.5 } else { 11.5 }))
                        .text_color(t.accent)
                        .child(metrics),
                ),
        )
        .child(bar)
}

pub fn progress_meter(
    t: Palette,
    progress: Option<&ProgressView>,
    phase: f32,
    style: ProgressStyle,
    animate: bool,
    compact: bool,
) -> gpui_kit::Div {
    match style {
        ProgressStyle::MaterialLine => material_wave_bar(t, progress, phase, animate, compact),
        ProgressStyle::WaterFill => clavis_wave_bar(t, progress, phase, animate, compact),
    }
}

pub fn progress_metrics(progress: &ProgressView) -> String {
    let mut parts = Vec::new();
    if let Some(speed) = progress.speed.filter(|speed| *speed > 0.0) {
        parts.push(format!(
            "{}/s",
            crate::model::format_bytes(speed.max(0.0).round() as u64)
        ));
    }
    if let Some(total) = progress.total.filter(|total| *total > 0.0) {
        let percent = (progress.completed / total * 100.0).clamp(0.0, 100.0);
        parts.push(format!("{percent:.0}%"));
    } else if progress.completed > 0.0 && progress.speed.is_none() {
        parts.push(crate::model::format_bytes(
            progress.completed.max(0.0) as u64
        ));
    }
    parts.join(" · ")
}

pub fn icon_progress_bar(
    t: Palette,
    progress: IconProgress,
    phase: f32,
    animate: bool,
    compact: bool,
) -> gpui_kit::Div {
    let determinate = progress.total > 0;
    let view = ProgressView {
        kind: None,
        label: "图标缓存".into(),
        completed: progress.done as f64,
        total: determinate.then_some(progress.total as f64),
        speed: None,
        seq: 0,
        file: None,
        action: None,
        downloading: Some(true),
    };
    let meta = if determinate {
        format!(
            "{}/{} · {:.0}%",
            progress.done,
            progress.total,
            progress.done as f64 / progress.total as f64 * 100.0
        )
    } else {
        "准备中".to_string()
    };
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.text_muted)
                        .child(if determinate {
                            "正在缓存图标资源"
                        } else {
                            "正在准备图标清单"
                        }),
                )
                .child(
                    div()
                        .font_family(crate::app::data_font())
                        .text_size(px(10.5))
                        .text_color(t.accent)
                        .child(meta),
                ),
        )
        .child(progress_meter(
            t,
            Some(&view),
            phase,
            ProgressStyle::MaterialLine,
            animate,
            compact,
        ))
}

fn material_wave_bar(
    t: Palette,
    progress: Option<&ProgressView>,
    phase: f32,
    animate: bool,
    compact: bool,
) -> gpui_kit::Div {
    let height = if compact { 26. } else { 38. };
    let line_width = if compact { 3.6 } else { 4.8 };
    let amplitude = if compact { 4.4 } else { 8.4 };
    let dot = if compact { 5. } else { 7. };
    let track_color = t.wave_track;
    let accent = t.accent;
    let total = progress.and_then(|progress| progress.total.filter(|total| *total > 0.0));
    let ratio = progress
        .and_then(|progress| total.map(|total| (progress.completed / total).clamp(0.0, 1.0) as f32))
        .unwrap_or(0.0);
    let indeterminate = progress.is_some() && total.is_none();
    let active = progress.is_some();
    let phase = if animate { phase } else { 0.25 };

    div()
        .relative()
        .w_full()
        .h(px(height))
        .child(
            gpui_kit::canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let width = bounds.size.width.as_f32();
                    let height = bounds.size.height.as_f32();
                    if width <= 0.0 || height <= 0.0 {
                        return;
                    }
                    let origin = bounds.origin;
                    let pad = line_width * 0.75;
                    let left = pad;
                    let right = (width - pad).max(left + 1.0);
                    let center_y = height * 0.5;
                    let track_width = right - left;
                    let to_point = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
                    paint_polyline(
                        &[to_point(left, center_y), to_point(right, center_y)],
                        line_width,
                        track_color,
                        window,
                    );
                    if !active {
                        return;
                    }
                    if let Some(ratio) = indeterminate
                        .then_some(dirichlet_phase(phase))
                        .or_else(|| (!indeterminate).then_some(ratio))
                    {
                        let (start_x, end_x) = if indeterminate {
                            let segment = track_width * 0.36;
                            let start = left + track_width * ratio;
                            (start, (start + segment).min(right))
                        } else {
                            (left, left + track_width * ratio.clamp(0.0, 1.0))
                        };
                        if end_x > start_x + 0.5 {
                            let point_count = 96usize;
                            let mut points = Vec::with_capacity(point_count + 1);
                            let wave_length = if compact { 30.0 } else { 54.0 };
                            for index in 0..=point_count {
                                let u = index as f32 / point_count as f32;
                                let x = start_x + (end_x - start_x) * u;
                                let envelope = 0.30 + 0.70 * (std::f32::consts::PI * u).sin();
                                let y = center_y
                                    + amplitude
                                        * envelope
                                        * ((x / wave_length) * std::f32::consts::TAU
                                            - phase * std::f32::consts::TAU)
                                            .sin();
                                points.push(to_point(x, y));
                            }
                            paint_polyline(&points, line_width * 2.6, accent.opacity(0.20), window);
                            paint_polyline(&points, line_width, accent, window);
                        }
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .right(px(2.))
                .top(px((height - dot) * 0.5))
                .size(px(dot))
                .rounded_full()
                .bg(track_color),
        )
}

fn clavis_wave_bar(
    t: Palette,
    progress: Option<&ProgressView>,
    phase: f32,
    animate: bool,
    compact: bool,
) -> gpui_kit::Div {
    let height = if compact { 20. } else { 30. };
    let track_height: f32 = if compact { 4.2 } else { 6.0 };
    let radius = track_height * 0.5;
    let amplitude: f32 = if compact { 2.0 } else { 2.5 };
    let gap: f32 = if compact { 6.0 } else { 10.0 };
    let fade_length: f32 = if compact { 22.0 } else { 30.0 };
    let wave_frequency = 0.12;
    let secondary_frequency = 1.5;
    let secondary_amplitude = 0.3;
    let wave_bias = 1.3;
    let accent = t.accent;
    let track_color = accent.opacity(0.28);
    let total = progress.and_then(|progress| progress.total.filter(|total| *total > 0.0));
    let ratio = progress
        .and_then(|progress| total.map(|total| (progress.completed / total).clamp(0.0, 1.0) as f32))
        .unwrap_or(0.0);
    let indeterminate = progress.is_some() && total.is_none();
    let active = progress.is_some();
    let phase = if animate { phase } else { 0.25 };

    div().relative().w_full().h(px(height)).child(
        gpui_kit::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let width = bounds.size.width.as_f32();
                let height = bounds.size.height.as_f32();
                if width <= 0.0 || height <= 0.0 {
                    return;
                }
                let origin = bounds.origin;
                let center_y = height * 0.5;
                let to_point = |x: f32, y: f32| point(origin.x + px(x), origin.y + px(y));
                let draw_track = |start: f32, end: f32, window: &mut Window| {
                    if end > start + 0.5 {
                        paint_polyline(
                            &[
                                to_point(start + radius, center_y),
                                to_point((end - radius).max(start + radius), center_y),
                            ],
                            track_height,
                            track_color,
                            window,
                        );
                    }
                };
                if !active {
                    draw_track(0.0, width, window);
                    return;
                }
                let playhead_ratio = if indeterminate {
                    let cycle = phase.rem_euclid(1.0);
                    let triangle = 1.0 - (2.0 * cycle - 1.0).abs();
                    0.06 + 0.86 * triangle
                } else {
                    ratio.clamp(0.0, 1.0)
                };
                let visual_x = width * playhead_ratio;
                let has_split = visual_x > 0.0 && visual_x < width;
                let played_end = if has_split {
                    (visual_x - gap * 0.5).max(0.0)
                } else {
                    visual_x.clamp(0.0, width)
                };
                let remaining_start = if has_split {
                    (visual_x + gap * 0.5).min(width)
                } else {
                    visual_x.clamp(0.0, width)
                };
                if remaining_start < width {
                    draw_track(remaining_start, width, window);
                }
                if played_end <= 0.5 {
                    return;
                }
                let mut builder = PathBuilder::fill();
                if played_end < radius * 2.0 {
                    let r = played_end * 0.5;
                    let steps = 16usize;
                    for index in 0..=steps {
                        let angle = index as f32 / steps as f32 * std::f32::consts::TAU;
                        let p = to_point(r + angle.cos() * r, center_y + angle.sin() * r);
                        if index == 0 {
                            builder.move_to(p);
                        } else {
                            builder.line_to(p);
                        }
                    }
                    builder.close();
                } else {
                    let end_center = played_end - radius;
                    let half = track_height * 0.5;
                    let arc_steps = 12usize;
                    builder.move_to(to_point(end_center, center_y + half));
                    builder.line_to(to_point(radius, center_y + half));
                    for index in 1..=arc_steps {
                        let t = index as f32 / arc_steps as f32;
                        let angle = std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
                        builder.line_to(to_point(
                            radius + angle.cos() * radius,
                            center_y + angle.sin() * radius,
                        ));
                    }
                    let top_left = radius;
                    let top_right = end_center;
                    let samples = ((top_right - top_left) / 1.5).ceil().max(8.0) as usize;
                    for index in 0..=samples {
                        let t = index as f32 / samples as f32;
                        let x = top_left + (top_right - top_left) * t;
                        let left_dist = x - radius;
                        let right_dist = end_center - x;
                        let mut envelope = 1.0_f32;
                        if left_dist < fade_length {
                            envelope =
                                (left_dist / fade_length * std::f32::consts::FRAC_PI_2).sin();
                        }
                        if right_dist < fade_length {
                            let right_env =
                                (right_dist / fade_length * std::f32::consts::FRAC_PI_2).sin();
                            envelope = envelope.min(right_env);
                        }
                        let wave1 = (x * wave_frequency - phase * std::f32::consts::TAU).sin();
                        let wave2 = (x * wave_frequency * secondary_frequency
                            - phase * std::f32::consts::TAU * 2.0)
                            .sin()
                            * secondary_amplitude;
                        let combined =
                            ((wave1 + wave2 + wave_bias) / (2.0 * wave_bias)).clamp(0.0, 1.0);
                        let y = center_y - half - combined * amplitude * envelope.max(0.0);
                        builder.line_to(to_point(x, y));
                    }
                    for index in 0..=arc_steps {
                        let t = index as f32 / arc_steps as f32;
                        let angle = -std::f32::consts::FRAC_PI_2 + t * std::f32::consts::PI;
                        builder.line_to(to_point(
                            end_center + angle.cos() * radius,
                            center_y + angle.sin() * radius,
                        ));
                    }
                    builder.close();
                }
                if let Ok(path) = builder.build() {
                    window.paint_path(path, accent);
                }
            },
        )
        .size_full(),
    )
}

fn dirichlet_phase(phase: f32) -> f32 {
    let cycle = (phase * 0.72) % 1.0;
    cycle * 1.18 - 0.09
}

pub(crate) fn paint_polyline(
    points: &[gpui_kit::Point<Pixels>],
    line_width: f32,
    color: Hsla,
    window: &mut Window,
) {
    let Some((first, rest)) = points.split_first() else {
        return;
    };
    let style = PathStyle::Stroke(StrokeOptions {
        line_width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 1.0,
    });
    let mut builder = PathBuilder::stroke(px(line_width)).with_style(style);
    builder.move_to(*first);
    for point in rest {
        builder.line_to(*point);
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

pub fn mono(text: impl Into<gpui_kit::SharedString>, size: f32, color: Hsla) -> gpui_kit::Div {
    div()
        .font_family(crate::app::data_font())
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}

pub fn hline(t: Palette) -> gpui_kit::Div {
    div().h(px(1.)).w_full().bg(t.border_soft)
}
