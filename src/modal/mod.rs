use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{AnimationExt, ClickEvent, ClipboardItem, ElementId, FontWeight, Window, div, px};
use ww_launcher::backend::BackendConfig;

use crate::app::{
    ConfirmAction, ConfirmDialog, FontTarget, LauncherView, MetaField, Modal, ProgressView,
    ToastKind, UpdateMirrorField,
};
use crate::components::{
    ButtonKind, card, hline, icon_button, progress_bar, segmented_option, small_button,
};
use crate::icons::{AppIcon, icon};
use crate::model::LogLookup;
use crate::model::format_bytes;
use crate::motion;
use crate::theme::Palette;

mod appearance;
mod backend;
mod confirm;
mod info;
mod kurobbs_menu;
mod wallpaper;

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
            Modal::Confirm(dialog) => self.render_modal_confirm(t, dialog, cx),
            Modal::EditConfig { key, description } => {
                self.render_modal_edit_config(t, key, description, cx)
            }
            Modal::EditGameDir => self.render_modal_edit_game_dir(t, cx),
            Modal::EditMeta(field) => self.render_modal_edit_meta(t, field, cx),
            Modal::Log(lookup) => self.render_modal_log(t, lookup, cx),
            Modal::Wallpaper => self.render_modal_wallpaper(t, cx),
            Modal::Backend => self.render_modal_backend(t, cx),
            Modal::EditUpdateMirror(field) => self.render_modal_edit_update_mirror(t, field, cx),
            Modal::EditThemeColor => self.render_modal_edit_theme_color(t, cx),
            Modal::FontPicker(target) => self.render_modal_font_picker(t, target, cx),
            Modal::WallpaperPath => self.render_modal_wallpaper_path(t, cx),
            Modal::GachaUrl => self.render_modal_gacha_url(t, cx),
            Modal::Stamina => self.render_modal_stamina(t, cx),
            Modal::KurobbsAccountMenu => self.render_modal_kurobbs_account_menu(t, cx),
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
            Modal::Stamina => 13,
            Modal::GachaUrl => 14,
            Modal::KurobbsAccountMenu => 15,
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
                | Modal::EditMeta(_)
                | Modal::GachaUrl
                | Modal::Stamina
                | Modal::KurobbsAccountMenu => {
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
