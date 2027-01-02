use super::*;

impl LauncherView {
    pub(super) fn render_modal_log(
        &self,
        t: Palette,
        lookup: &LogLookup,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let url = lookup.url.clone().unwrap_or_default();
        let reason = match lookup.reason.as_deref() {
            Some("log_missing") => "未找到 game.log，请先启动一次游戏。".to_string(),
            Some("url_not_found") => "已找到 game.log，但未解析出抽卡记录链接。".to_string(),
            Some(other) => other.to_string(),
            None => "未找到日志链接".to_string(),
        };
        let found = lookup.found && lookup.url.is_some();
        card(t)
            .w(px(520.))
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
                    .child("游戏日志"),
            )
            .child(if found {
                div()
                    .rounded(px(12.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.border)
                    .px(px(12.))
                    .py(px(10.))
                    .font_family(crate::app::data_font())
                    .text_size(px(11.5))
                    .text_color(t.text_secondary)
                    .child(url.clone())
                    .into_any_element()
            } else {
                div()
                    .text_size(px(13.))
                    .text_color(t.text_muted)
                    .child(reason)
                    .into_any_element()
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .when(found, |row| {
                        let url = url.clone();
                        row.child(small_button(
                            "log-copy",
                            "复制链接",
                            ButtonKind::Tonal,
                            t,
                            false,
                            cx.listener(move |this, _: &ClickEvent, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                                this.notify_ok("已复制日志链接");
                                cx.notify();
                            }),
                        ))
                    })
                    .child(small_button(
                        "log-close",
                        "关闭",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn render_modal_wallpaper_path(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        card(t)
        .w(px(560.))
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
                .child("输入本地壁纸路径"),
        )
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(20.))
                .text_color(t.text_muted)
                .child("填写单张图片或文件夹的完整路径，支持 jpg / jpeg / png / webp / gif / bmp；文件夹只读取第一层。支持 ~/ 开头。"),
        )
        .child(
            div()
                .rounded(px(12.))
                .bg(t.input)
                .border_1()
                .border_color(t.border)
                .px(px(10.))
                .py(px(6.))
                .child(Input::new(&self.text_input).id("wallpaper-path-input").w_full()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap(px(8.))
                .child(small_button(
                    "wallpaper-path-cancel",
                    "取消",
                    ButtonKind::Outline,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.modal = Modal::Wallpaper;
                        cx.notify();
                    }),
                ))
                .child(small_button(
                    "wallpaper-path-save",
                    "保存路径",
                    ButtonKind::Filled,
                    t,
                    false,
                    cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.save_wallpaper_path(cx);
                    }),
                )),
        )
        .into_any_element()
    }

    pub(super) fn render_modal_gacha_url(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        card(t)
            .w(px(580.))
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
                    .child("粘贴抽卡记录链接"),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(20.))
                    .text_color(t.text_muted)
                    .child("粘贴在游戏内打开抽卡记录时出现的链接，或包含 record_id、player_id、svr_id、gacha_type 的文本。将拉取全部卡池并合并进本地缓存。"),
            )
            .child(
                div()
                    .rounded(px(12.))
                    .bg(t.input)
                    .border_1()
                    .border_color(t.border)
                    .px(px(10.))
                    .py(px(6.))
                    .child(Input::new(&self.text_input).id("gacha-url-input").w_full()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap(px(8.))
                    .child(small_button(
                        "gacha-url-cancel",
                        "取消",
                        ButtonKind::Outline,
                        t,
                        false,
                        cx.listener(|this, _: &ClickEvent, _, cx| this.close_modal(cx)),
                    ))
                    .child(small_button(
                        "gacha-url-submit",
                        "开始导入",
                        ButtonKind::Filled,
                        t,
                        self.gacha_sync_busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.submit_gacha_url(cx);
                        }),
                    )),
            )
            .into_any_element()
    }
}
