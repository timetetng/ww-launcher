use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnimationExt, AnyElement, ClickEvent, ElementId, Entity, FontWeight, Hsla, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, div, point, px, rgba,
};

use crate::app::{FontTarget, LauncherView, MetaField, Page, SettingsTab};
use crate::bezier::{
    BEZIER_CHART, BEZIER_PAD, BEZIER_Y_MIN, bezier_chart_point, bezier_handle_positions,
    bezier_values_at,
};
use crate::components::{
    ButtonKind, card, hline, icon_button, icon_text_button, paint_polyline, section_title,
    segmented_option, small_button, soft_card, tag, toggle_switch,
};
use crate::icons::{AppIcon, icon};
use crate::model::settings_path;
use crate::motion;
use crate::theme::{Palette, parse_hex_color};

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

mod appearance;
mod kurobbs_login;
mod maintenance;
mod runtime;
mod view;
