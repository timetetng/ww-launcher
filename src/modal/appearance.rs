use super::*;

impl LauncherView {
    pub(super) fn render_modal_edit_theme_color(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        card(t)
        .w(px(460.))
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
                .child("自定义主题色"),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(20.))
                .text_color(t.text_muted)
                .child("输入十六进制颜色（例如 #7FE0E6 或 #7EE），将生成整组 Material 配色并覆盖壁纸取色。"),
        )
        .child(
            div()
                .rounded(px(12.))
                .bg(t.input)
                .border_1()
                .border_color(t.border)
                .px(px(10.))
                .py(px(6.))
                .child(Input::new(&self.text_input).id("theme-color-input").w_full()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(small_button(
                    "theme-color-cancel",
                    "取消",
                    ButtonKind::Outline,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.modal = Modal::None;
                        cx.notify();
                    }),
                ))
                .child(small_button(
                    "theme-color-save",
                    "应用颜色",
                    ButtonKind::Filled,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_theme_color(cx);
                    }),
                )),
        )
        .into_any_element()
    }

    pub(super) fn render_modal_font_picker(
        &self,
        t: Palette,
        target: &FontTarget,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let target = *target;
        let current = match target {
            crate::app::FontTarget::Ui => self.settings.ui_font.clone(),
            crate::app::FontTarget::Data => self.settings.data_font.clone(),
        };
        let title = match target {
            crate::app::FontTarget::Ui => "选择界面字体",
            crate::app::FontTarget::Data => "选择等宽数据字体",
        };
        let query = self.font_search.read(cx).value().trim().to_lowercase();
        let total_fonts = self.system_fonts.len();
        let fonts: Vec<String> = self
            .system_fonts
            .iter()
            .filter(|font| query.is_empty() || font.to_lowercase().contains(&query))
            .cloned()
            .collect();
        card(t)
            .w(px(540.))
            .bg(t.panel_strong)
            .p(px(22.))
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
                            .text_size(px(19.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.text)
                            .child(title),
                    )
                    .child(icon_button(
                        "font-picker-close",
                        AppIcon::Close,
                        14.,
                        t,
                        t.chip_hover,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.modal = Modal::None;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(t.text_muted)
                    .child(format!(
                        "从 {} 款已安装字体中选择，当前：{}",
                        total_fonts, current
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .child("搜索字体"),
                    )
                    .child(
                        Input::new(&self.font_search)
                            .id("font-picker-search")
                            .w_full(),
                    ),
            )
            .child(
                div()
                    .id("font-picker-list")
                    .h(px(340.))
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(fonts.into_iter().map(|font| {
                        let selected = font == current;
                        let label = font.clone();
                        let font_for_click = font.clone();
                        div()
                            .id(format!("font-option-{font}"))
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(12.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(10.))
                            .when(selected, |row| row.bg(t.selected))
                            .when(!selected, |row| {
                                row.hover(move |style| style.bg(t.row_hover))
                            })
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.select_font(target, font_for_click.clone(), cx);
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .font_family(font.clone())
                                            .text_size(px(14.))
                                            .text_color(t.text)
                                            .child(label.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(font.clone())
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child("潮汐驾驶台 Aa 123"),
                                    ),
                            )
                            .when(selected, |row| {
                                row.child(icon(AppIcon::Check, 16., t.accent))
                            })
                    })),
            )
            .into_any_element()
    }
}
