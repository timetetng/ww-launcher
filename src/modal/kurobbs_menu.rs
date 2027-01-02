use super::*;
use crate::app::{Page, SettingsTab};

fn account_menu_item(
    id: &'static str,
    label: String,
    danger: bool,
    t: Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .h(px(38.))
        .px(px(12.))
        .rounded(px(10.))
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |style| {
            style.bg(if danger {
                t.error_container
            } else {
                t.row_hover
            })
        })
        .on_click(on_click)
        .child(
            div()
                .text_size(px(12.5))
                .text_color(if danger { t.error } else { t.text })
                .child(label),
        )
}

impl LauncherView {
    pub(super) fn render_modal_kurobbs_account_menu(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let account = self
            .kurobbs_login
            .config
            .as_ref()
            .map(|config| {
                config
                    .selected_account()
                    .map(|account| {
                        if account.role_name.is_empty() {
                            account.role_id.to_string()
                        } else {
                            format!("{}（{}）", account.role_name, account.role_id)
                        }
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let token = self
            .kurobbs_login
            .config
            .as_ref()
            .map(|config| config.token.trim().to_string())
            .filter(|token| !token.is_empty());

        let mut menu = card(t)
            .w(px(300.))
            .bg(t.panel_strong)
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.text)
                    .child("库街区账号"),
            );
        if !account.is_empty() {
            menu = menu.child(
                div()
                    .pb(px(4.))
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .child(format!("当前账号：{account}")),
            );
        }
        menu = menu.child(account_menu_item(
            "kurobbs-menu-switch",
            "切换账号".into(),
            false,
            t,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.modal = Modal::None;
                this.navigate(Page::Settings, cx);
                this.select_settings_tab(SettingsTab::Kurobbs, cx);
                this.refresh_kurobbs_accounts(cx);
                cx.notify();
            }),
        ));
        if let Some(token) = token {
            menu = menu.child(account_menu_item(
                "kurobbs-menu-export-token",
                "导出 token".into(),
                false,
                t,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(token.clone()));
                    this.notify_ok("token 已复制到剪贴板");
                    this.modal = Modal::None;
                    cx.notify();
                }),
            ));
        }
        menu.child(account_menu_item(
            "kurobbs-menu-logout",
            "退出登录".into(),
            true,
            t,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.open_kurobbs_logout_confirm(cx);
            }),
        ))
        .child(div().pt(px(4.)).flex().justify_end().child(small_button(
            "kurobbs-menu-cancel",
            "取消",
            ButtonKind::Outline,
            t,
            false,
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.modal = Modal::None;
                cx.notify();
            }),
        )))
        .into_any_element()
    }
}
