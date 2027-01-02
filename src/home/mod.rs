use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, ClickEvent, ElementId, FontWeight, Hsla, TimedTransformation, Transformation,
    div, px, rgba,
};

use crate::app::{LauncherView, LogTone, ProgressView, TIER_LABELS, data_font};
use crate::components::{glass, progress_meter};
use crate::format::{format_bytes, format_bytes_u64, format_eta, format_speed};
use crate::icons::{AppIcon, icon};
use crate::motion;
use crate::theme::Palette;

const RAIL_WIDTH: f32 = 356.0;
const RAIL_PADDING_X: f32 = 19.0;
const RAIL_INNER_WIDTH: f32 = RAIL_WIDTH - RAIL_PADDING_X * 2.0;

#[derive(Clone, Copy)]
enum RailButtonKind {
    Solid,
    Line,
    Danger,
}

fn rail_panel(t: Palette, border: Hsla) -> gpui_kit::Div {
    div()
        .w_full()
        .pt(px(17.))
        .px(px(RAIL_PADDING_X))
        .pb(px(15.))
        .rounded(px(17.))
        .bg(t.panel)
        .border_1()
        .border_color(border)
        .shadow(vec![
            gpui_kit::BoxShadow::new(px(0.), px(24.), Hsla::from(rgba(0x000000F2)))
                .blur_radius(px(54.))
                .spread_radius(px(-28.)),
            gpui_kit::BoxShadow::new(px(0.), px(1.), Hsla::from(rgba(0xEFF6F30F)))
                .blur_radius(px(0.))
                .inset(),
        ])
}

fn panel_heading() -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(10.))
}

fn panel_title(t: Palette) -> gpui_kit::Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
}

fn panel_icon(kind: AppIcon, size: f32, color: Hsla, spin: bool, animate: bool) -> gpui_kit::Svg {
    let svg = icon(kind, size, color);
    if spin && animate {
        svg.with_timed_transformation(TimedTransformation::rotation(
            std::time::Duration::from_millis(900),
            Transformation::default(),
        ))
    } else {
        svg
    }
}

fn panel_note(t: Palette, text: impl Into<gpui_kit::SharedString>) -> gpui_kit::Div {
    div()
        .mt(px(11.))
        .pt(px(9.))
        .border_t_1()
        .border_color(t.border_soft)
        .text_size(px(11.5))
        .line_height(px(19.))
        .text_color(t.text_muted)
        .child(text.into())
}

fn panel_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    kind: RailButtonKind,
    t: Palette,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let (bg, fg, border, hover_bg, hover_border) = match kind {
        RailButtonKind::Solid => (
            t.accent,
            t.on_accent,
            t.accent,
            t.accent_hover,
            t.accent_hover,
        ),
        RailButtonKind::Line => (
            Hsla::from(rgba(0x00000000)),
            t.text,
            t.border,
            t.accent.opacity(0.08),
            t.accent,
        ),
        RailButtonKind::Danger => (
            Hsla::from(rgba(0x00000000)),
            t.error,
            Hsla::from(rgba(0x00000000)),
            t.error.opacity(0.09),
            Hsla::from(rgba(0x00000000)),
        ),
    };
    let px_space = if matches!(kind, RailButtonKind::Danger) {
        7.0
    } else {
        13.0
    };
    div()
        .id(id)
        .h(px(33.))
        .px(px(px_space))
        .rounded(px(9.))
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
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
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(label.into()),
        )
}

mod activity;
mod progress;
mod stamina;
mod stats_page;
mod status;

pub(crate) use stats_page::{StatsSnapshot, StatsTab, icon_requests_for_snapshot, stats_scale};

fn home_fact(
    t: Palette,
    label: impl Into<gpui_kit::SharedString>,
    value: String,
    color: Hsla,
) -> gpui_kit::Div {
    let label: gpui_kit::SharedString = label.into();
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(11.5))
                .text_color(t.text_muted)
                .child(label),
        )
        .child(
            div()
                .font_family(data_font())
                .text_size(px(11.))
                .text_color(color)
                .child(value),
        )
}
