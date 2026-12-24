use gpui_kit::prelude::*;
use gpui_kit::{Hsla, div, px, relative, rgba};

use crate::app::{DATA_FONT, ProgressView};
use crate::icons::{AppIcon, icon};
use crate::motion;
use crate::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Filled,
    Tonal,
    Outline,
    Text,
    Danger,
}

pub fn card(t: Palette) -> gpui_kit::Div {
    div()
        .rounded(px(24.))
        .bg(t.panel)
        .border_1()
        .border_color(t.border)
}

pub fn soft_card(t: Palette) -> gpui_kit::Div {
    div()
        .rounded(px(18.))
        .bg(t.surface_dim)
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
    let (bg, hover_bg, fg, border) = match kind {
        ButtonKind::Filled => (t.accent, t.accent_hover, t.on_accent, t.accent),
        ButtonKind::Tonal => (
            t.primary_container,
            t.secondary_container,
            t.on_primary_container,
            t.primary_container,
        ),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.row_hover, t.text, t.border),
        ButtonKind::Text => (
            Hsla::from(rgba(0x00000000)),
            t.row_hover,
            t.accent,
            Hsla::from(rgba(0x00000000)),
        ),
        ButtonKind::Danger => (
            t.error_container,
            t.error_container,
            t.on_error_container,
            t.error,
        ),
    };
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
                .hover(move |style| style.bg(hover_bg))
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
    let (bg, hover_bg, fg, border) = match kind {
        ButtonKind::Filled => (t.accent, t.accent_hover, t.on_accent, t.accent),
        ButtonKind::Tonal => (
            t.primary_container,
            t.secondary_container,
            t.on_primary_container,
            t.primary_container,
        ),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.row_hover, t.text, t.border),
        ButtonKind::Text => (
            Hsla::from(rgba(0x00000000)),
            t.row_hover,
            t.accent,
            Hsla::from(rgba(0x00000000)),
        ),
        ButtonKind::Danger => (
            t.error_container,
            t.error_container,
            t.on_error_container,
            t.error,
        ),
    };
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
                .hover(move |style| style.bg(hover_bg))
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
    let (bg, hover_bg, border) = match button_kind {
        ButtonKind::Filled => (t.accent, t.accent_hover, t.accent),
        ButtonKind::Tonal => (
            t.primary_container,
            t.secondary_container,
            t.primary_container,
        ),
        ButtonKind::Outline => (Hsla::from(rgba(0x00000000)), t.row_hover, t.border),
        ButtonKind::Text => (
            Hsla::from(rgba(0x00000000)),
            t.row_hover,
            Hsla::from(rgba(0x00000000)),
        ),
        ButtonKind::Danger => (t.error_container, t.error_container, t.error),
    };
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
                .hover(move |style| style.bg(hover_bg))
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
        .on_click(on_click)
        .child(div().size(px(18.)).rounded_full().bg(if checked {
            t.on_accent
        } else {
            t.text_muted
        }))
}

pub fn segmented_option(
    id: &'static str,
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
            style.bg(if selected {
                t.primary_container
            } else {
                t.row_hover
            })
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

pub fn wave_progress(
    t: Palette,
    progress: Option<&ProgressView>,
    phase: f32,
    wave_enabled: bool,
    compact: bool,
) -> gpui_kit::Div {
    let active = progress.is_some();
    let total = progress.and_then(|p| p.total).filter(|total| *total > 0.0);
    let ratio = progress
        .and_then(|p| total.map(|total| ((p.completed / total).clamp(0.0, 1.0)) as f32))
        .unwrap_or(0.0);
    let bars: Vec<_> = (0..44)
        .map(|index| {
            let level = if progress.is_some() {
                if total.is_some() {
                    let filled = (index as f32 + 0.5) / 44.0 <= ratio.max(0.04);
                    if filled {
                        motion::wave_level(index, phase)
                    } else {
                        0.22
                    }
                } else {
                    motion::wave_level(index, phase)
                }
            } else {
                0.25 + 0.08 * ((index as f32 * 0.62).sin() * 0.5 + 0.5)
            };
            let height = if compact { 16. } else { 34. };
            let bar_h = px(3.0 + level.clamp(0.0, 1.0) * (height - 3.0));
            let color = if let Some(_progress) = progress {
                if total.is_some() {
                    let filled = (index as f32 + 0.5) / 44.0 <= ratio.max(0.04);
                    if filled {
                        t.accent
                    } else {
                        t.text_faint.opacity(0.45)
                    }
                } else {
                    t.accent.opacity(0.45 + 0.55 * level)
                }
            } else {
                t.text_faint.opacity(0.45)
            };
            div()
                .flex_1()
                .h(bar_h)
                .rounded_full()
                .bg(color)
                .opacity(if active { 1.0 } else { 0.75 })
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(7.))
        .child(
            div()
                .h(px(if compact { 20. } else { 38. }))
                .w_full()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(3.))
                .children(bars),
        )
        .when(total.is_some(), |wrapper| {
            let ratio = ratio.clamp(0.015, 1.0);
            wrapper.child(
                div()
                    .h(px(4.))
                    .w_full()
                    .rounded_full()
                    .bg(t.wave_track)
                    .child(
                        div()
                            .h_full()
                            .w(relative(ratio))
                            .rounded_full()
                            .bg(t.accent),
                    ),
            )
        })
        .when(total.is_none() && active && wave_enabled, |wrapper| {
            let left = (phase * 0.72).clamp(0.0, 1.0);
            wrapper.child(
                div()
                    .h(px(4.))
                    .w_full()
                    .rounded_full()
                    .bg(t.wave_track)
                    .relative()
                    .child(
                        div()
                            .absolute()
                            .h_full()
                            .w(relative(0.28))
                            .left(relative(left))
                            .rounded_full()
                            .bg(t.accent),
                    ),
            )
        })
        .child(
            div()
                .text_size(px(if compact { 11. } else { 12. }))
                .font_family(DATA_FONT)
                .text_color(t.text_muted)
                .child(progress_text(progress)),
        )
}

fn progress_text(progress: Option<&ProgressView>) -> String {
    let Some(progress) = progress else {
        return t_idle_text();
    };
    if let Some(total) = progress.total.filter(|total| *total > 0.0) {
        return format!(
            "{} · {:.0}%",
            progress.label,
            (progress.completed / total * 100.0).clamp(0.0, 100.0)
        );
    }
    if progress.completed > 0.0 {
        format!(
            "{} · {}",
            progress.label,
            crate::model::format_bytes(progress.completed.max(0.0) as u64)
        )
    } else {
        progress.label.clone()
    }
}

fn t_idle_text() -> String {
    "准备就绪".into()
}

pub fn mono(text: impl Into<gpui_kit::SharedString>, size: f32, color: Hsla) -> gpui_kit::Div {
    div()
        .font_family(DATA_FONT)
        .text_size(px(size))
        .text_color(color)
        .child(text.into())
}

pub fn hline(t: Palette) -> gpui_kit::Div {
    div().h(px(1.)).w_full().bg(t.border_soft)
}
