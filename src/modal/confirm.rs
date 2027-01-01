use super::*;

impl LauncherView {
    pub(super) fn render_modal_confirm(
        &self,
        t: Palette,
        dialog: &ConfirmDialog,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let dialog = dialog.clone();
        let action = dialog.action.clone();
        let title = dialog.title.clone();
        let message = dialog.message.clone();
        let confirm_label = dialog.confirm_label.clone();
        let danger = dialog.danger;
        let rememberable = matches!(&action, ConfirmAction::Checkout(_));
        let remember = self.confirm_remember;
        card(t)
            .w(px(440.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .size(px(36.))
                            .rounded_full()
                            .bg(if danger {
                                t.error_container
                            } else {
                                t.primary_container
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if danger {
                                    AppIcon::Warning
                                } else {
                                    AppIcon::Info
                                },
                                17.,
                                if danger { t.error } else { t.accent },
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(title),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(21.))
                    .text_color(t.text_secondary)
                    .child(message),
            )
            .when(rememberable, |dialog| {
                dialog.child(
                    div()
                        .id("confirm-remember")
                        .rounded(px(8.))
                        .px(px(6.))
                        .py(px(4.))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .cursor_pointer()
                        .hover(move |style| style.bg(t.row_hover))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.confirm_remember = !this.confirm_remember;
                            cx.notify();
                        }))
                        .child(
                            div()
                                .size(px(16.))
                                .rounded(px(4.))
                                .border_1()
                                .border_color(if remember { t.accent } else { t.border })
                                .when(remember, |mark| mark.bg(t.accent))
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(remember, |mark| {
                                    mark.child(icon(AppIcon::Check, 11., t.on_accent))
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.text_secondary)
                                .child("以后切换服务器不再提示"),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(small_button(
                        "modal-cancel",
                        "取消",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                    ))
                    .child(small_button(
                        "modal-confirm",
                        confirm_label,
                        if danger {
                            ButtonKind::Danger
                        } else {
                            ButtonKind::Filled
                        },
                        t,
                        false,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let action = action.clone();
                            this.confirm_action(action, cx);
                        }),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn render_modal_edit_config(
        &self,
        t: Palette,
        key: &String,
        description: &String,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let key = key.clone();
        let key_for_save = key.clone();
        let description = description.clone();
        card(t)
            .w(px(480.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("编辑 ww-manager 配置"),
            )
            .child(
                div()
                    .font_family(crate::app::data_font())
                    .text_size(px(12.))
                    .text_color(t.accent)
                    .child(key),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(t.text_muted)
                    .child(description),
            )
            .child(
                div()
                    .rounded(px(12.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.border)
                    .px(px(10.))
                    .py(px(6.))
                    .child(Input::new(&self.text_input).id("config-input").w_full()),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(t.text_faint)
                    .child("布尔值请输入 true/false，数字直接输入，字符串可直接输入；保存后立即写入 ww-manager。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(small_button(
                        "edit-cancel",
                        "取消",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                    ))
                    .child(small_button(
                        "edit-save",
                        "保存",
                        ButtonKind::Filled,
                        t,
                        self.config_mutating,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.save_config_edit(&key_for_save, cx);
                        }),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn render_modal_edit_game_dir(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        card(t)
        .w(px(480.))
        .bg(t.panel_strong)
        .p(px(24.))
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_size(px(19.))
                .font_weight(FontWeight::BOLD)
                .text_color(t.text)
                .child("设置游戏目录"),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(20.))
                .text_color(t.text_muted)
                .child("填写《鸣潮》游戏安装根目录（包含游戏可执行文件的目录）。此路径保存在启动器应用设置中，会作为 game_path 传给 ww-manager。"),
        )
        .child(
            div()
                .rounded(px(12.))
                .bg(t.input)
                .border_1()
                .border_color(t.border)
                .px(px(10.))
                .py(px(6.))
                .child(Input::new(&self.text_input).id("game-dir-input").w_full()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(small_button(
                    "dir-cancel",
                    "取消",
                    ButtonKind::Outline,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                ))
                .child(small_button(
                    "dir-save",
                    "保存目录",
                    ButtonKind::Filled,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.save_game_dir(window, cx);
                    }),
                )),
        )
        .into_any_element()
    }

    pub(super) fn render_modal_edit_meta(
        &self,
        t: Palette,
        field: &MetaField,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let field = *field;
        card(t)
            .w(px(500.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child(field.title()),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .text_color(t.text_muted)
                    .child(field.description()),
            )
            .child(
                div()
                    .rounded(px(12.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.border)
                    .px(px(10.))
                    .py(px(6.))
                    .child(Input::new(&self.text_input).id("meta-input").w_full()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(small_button(
                        "meta-cancel",
                        "取消",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                    ))
                    .child(small_button(
                        "meta-save",
                        "保存",
                        ButtonKind::Filled,
                        t,
                        false,
                        cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.save_meta_edit(field, window, cx);
                        }),
                    )),
            )
            .into_any_element()
    }
}
