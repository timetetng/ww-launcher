use super::*;
use gpui_kit::ClipboardItem;
use gpui_kit::component::input::Input;

impl LauncherView {
    pub(crate) fn render_kurobbs_bind_banner(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        card(t)
            .p(px(14.))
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
                            .child("未绑定库街区"),
                    )
                    .child(
                        div().text_size(px(11.)).text_color(t.text_muted).child(
                            "绑定后可在首页显示体力角标，并在数据统计页同步每日数据与战绩。",
                        ),
                    ),
            )
            .child(small_button(
                "kurobbs-open-login",
                "去登录",
                ButtonKind::Filled,
                t,
                false,
                cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.select_settings_tab(SettingsTab::Kurobbs, cx);
                }),
            ))
    }

    pub(crate) fn render_kurobbs_login_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = &self.kurobbs_login;
        let logged_in = state
            .config
            .as_ref()
            .is_some_and(|config| config.has_token());
        let token_mask = state
            .config
            .as_ref()
            .map(|config| ww_launcher::kurobbs::login::masked_token(&config.token))
            .unwrap_or_else(|| "未绑定".into());
        let selected_summary = state
            .config
            .as_ref()
            .and_then(|config| config.selected_account())
            .map(|account| {
                let name = account.role_name.trim();
                if name.is_empty() {
                    format!("当前账号：{}", account.role_id)
                } else {
                    format!("当前账号：{name}（{}）", account.role_id)
                }
            })
            .unwrap_or_else(|| "尚未选择账号，读取账号列表后自动选择默认角色。".into());
        let config_file = ww_launcher::kurobbs::config::config_path(&crate::model::settings_path())
            .display()
            .to_string();
        let config_error = state.config_error.clone();
        let accounts_busy = state.accounts_busy;
        let accounts_error = state.accounts_error.clone();
        let has_accounts_error = accounts_error.is_some();
        let web_busy = state.web_busy;
        let web_url = state.web_url.clone();
        let accounts = state.accounts.clone();
        let accounts_empty = accounts.is_empty();
        let selected_role_id = state
            .config
            .as_ref()
            .map(|config| config.role_id.clone())
            .unwrap_or_default();
        let selected_server_id = state
            .config
            .as_ref()
            .map(|config| config.server_id.clone())
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                "库街区账号",
                                "登录后可在首页显示体力角标，并在数据统计页同步每日数据与战绩",
                            ))
                            .when(logged_in, |row| {
                                row.child(small_button(
                                    "kurobbs-logout",
                                    "退出登录",
                                    ButtonKind::Danger,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.open_kurobbs_logout_confirm(cx);
                                    }),
                                ))
                            }),
                    )
                    .when_some(config_error, |card, error| {
                        card.child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.error)
                                .child(format!("读取库街区配置失败：{error}")),
                        )
                    })
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child(if logged_in {
                                        "已绑定库街区"
                                    } else {
                                        "未绑定库街区"
                                    }),
                            )
                            .when(logged_in, |inner| {
                                inner
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(t.text_muted)
                                            .child(format!("token：{token_mask}")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.text_secondary)
                                            .child(selected_summary.clone()),
                                    )
                            })
                            .when(!logged_in, |inner| {
                                inner.child(
                                    div()
                                        .text_size(px(11.5))
                                        .line_height(px(18.))
                                        .text_color(t.text_muted)
                                        .child("尚未绑定库街区。点击下方「在浏览器中登录」，或在手动登录中粘贴 token。"),
                                )
                            }),
                    )
                    .child(div().h(px(1.)).bg(t.border_soft))
                    .child(section_title(
                        t,
                        "在浏览器中登录",
                        "打开本机 127.0.0.1 登录页，在浏览器中完成手机号验证码登录；页面使用当前壁纸与主题色",
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .when(!web_busy, |row| {
                                row.child(small_button(
                                    "kurobbs-login-start",
                                    "在浏览器中登录",
                                    ButtonKind::Filled,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.start_kurobbs_login(cx);
                                    }),
                                ))
                            })
                            .when(web_busy, |row| {
                                row.child(small_button(
                                    "kurobbs-login-wait",
                                    "等待浏览器登录…",
                                    ButtonKind::Tonal,
                                    t,
                                    true,
                                    |_, _, _| {},
                                ))
                                .child(small_button(
                                    "kurobbs-login-cancel",
                                    "取消登录",
                                    ButtonKind::Outline,
                                    t,
                                    false,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.cancel_kurobbs_login(cx);
                                    }),
                                ))
                            }),
                    )
                    .when_some(web_url, |card, url| {
                        card.child(
                            soft_card(t)
                                .px(px(14.))
                                .py(px(11.))
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .font_family(crate::app::data_font())
                                        .text_size(px(11.))
                                        .text_color(t.text_secondary)
                                        .child(url.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .gap(px(8.))
                                        .child(small_button(
                                            "kurobbs-link-open",
                                            "在浏览器打开",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            {
                                                let url = url.clone();
                                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                    if let Err(error) =
                                                        crate::app::open_kurobbs_login_url(&url)
                                                    {
                                                        this.notify_error(format!(
                                                            "无法打开浏览器：{error}"
                                                        ));
                                                        cx.notify();
                                                    }
                                                })
                                            },
                                        ))
                                        .child(small_button(
                                            "kurobbs-link-copy",
                                            "复制链接",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            {
                                                let url = url.clone();
                                                cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(url.clone()),
                                                    );
                                                    this.notify_ok("登录链接已复制");
                                                    cx.notify();
                                                })
                                            },
                                        )),
                                ),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("登录页仅监听本机 127.0.0.1 临时端口，完成后自动接收 token；最长等待 3 分钟。"),
                    )
                    .child(div().h(px(1.)).bg(t.border_soft))
                    .child(section_title(
                        t,
                        "手动登录",
                        "粘贴库街区客户端或网页获取的 token 完成绑定；手机号验证码登录请使用上方浏览器页面",
                    ))
                    .child(
                        div()
                            .rounded(px(12.))
                            .bg(t.input)
                            .border_1()
                            .border_color(t.border)
                            .px(px(10.))
                            .py(px(6.))
                            .child(
                                Input::new(&self.kurobbs_token_input)
                                    .id("kurobbs-token-input")
                                    .w_full(),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(small_button(
                                "kurobbs-token-save",
                                if state.token_save_busy {
                                    "校验中…"
                                } else {
                                    "保存 token"
                                },
                                ButtonKind::Filled,
                                t,
                                state.token_save_busy,
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.save_kurobbs_token(window, cx);
                                }),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child(format!("token 保存在 {config_file}（0600），界面和日志只显示掩码。")),
                    ),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                "账号列表",
                                "点击账号切换当前角色；统计与角标跟随当前账号",
                            ))
                            .when(logged_in, |row| {
                                row.child(small_button(
                                    "kurobbs-accounts-refresh",
                                    "刷新",
                                    ButtonKind::Outline,
                                    t,
                                    accounts_busy,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.refresh_kurobbs_accounts(cx);
                                    }),
                                ))
                            }),
                    )
                    .when(!logged_in, |card| {
                        card.child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.text_muted)
                                .child("绑定库街区后在此显示账号列表。"),
                        )
                    })
                    .when(logged_in && accounts_busy, |card| {
                        card.child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.text_muted)
                                .child("正在读取库街区账号列表…"),
                        )
                    })
                    .when_some(accounts_error, |card, error| {
                        card.child(
                            div()
                                .text_size(px(12.))
                                .text_color(t.error)
                                .child(format!("读取账号列表失败：{error}")),
                        )
                    })
                    .children(accounts.into_iter().enumerate().map(|(index, role)| {
                        let selected = role.role_id == selected_role_id
                            && role.server_id == selected_server_id;
                        let name = role.role_name.trim();
                        let title = if name.is_empty() {
                            role.role_id.clone()
                        } else {
                            format!("{name} {}", role.role_id)
                        };
                        let role_for_click = role.clone();
                        soft_card(t)
                            .id(("kurobbs-account", index))
                            .px(px(14.))
                            .py(px(11.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .when(selected, |row| {
                                row.bg(t.primary_container)
                                    .border_color(t.accent.opacity(0.5))
                            })
                            .when(!selected, |row| {
                                row.cursor_pointer()
                                    .hover(move |style| style.bg(t.row_hover))
                                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.switch_kurobbs_account(role_for_click.clone(), cx);
                                    }))
                            })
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
                                            .font_family(crate::app::data_font())
                                            .text_size(px(10.5))
                                            .text_color(t.text_muted)
                                            .child(format!(
                                                "roleId {} · serverId {}",
                                                role.role_id, role.server_id
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .when(role.is_default, |row| {
                                        row.child(tag(t, "默认", t.gold))
                                    })
                                    .when(selected, |row| {
                                        row.child(tag(t, "当前选中", t.accent))
                                    }),
                            )
                    }))
                    .when(
                        logged_in && !accounts_busy && accounts_empty && !has_accounts_error,
                        |card| {
                            card.child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(t.text_muted)
                                    .child("尚未读取到账号，点击刷新重试。"),
                            )
                        },
                    ),
            )
    }
}
