use super::*;

impl LauncherView {
    pub(super) fn render_onboarding_game_dir(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let branch = self.onboarding.branch;
        let locked = self.onboarding_locked();
        let pick_busy = self.onboarding_pick_busy;
        let saved = self.settings.game_dir.trim().to_string();
        let picked = self.onboarding.picked_dir.clone();
        let candidate = self.onboarding_dir_candidate(cx);
        let manual = self.onboarding_input.read(cx).value().trim().to_string();

        let branch_button = |value: OnboardingBranch, label: &'static str| {
            let selected = branch == Some(value);
            div()
                .id(("onboarding-branch", value as usize))
                .flex_1()
                .h(px(40.))
                .rounded(px(14.))
                .bg(if selected {
                    t.primary_container
                } else {
                    t.surface_dim
                })
                .border_1()
                .border_color(if selected { t.accent } else { t.border_soft })
                .flex()
                .items_center()
                .justify_center()
                .when(!locked, |item| {
                    item.cursor_pointer()
                        .hover(move |style| style.bg(t.row_hover))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.onboarding.branch = Some(value);
                            this.onboarding.error = None;
                            cx.notify();
                        }))
                })
                .when(locked, |item| item.opacity(0.6))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if selected {
                            t.on_primary_container
                        } else {
                            t.text
                        })
                        .child(label),
                )
        };

        let mut section = div().flex().flex_col().gap(px(10.)).child(
            div()
                .flex()
                .flex_row()
                .gap(px(8.))
                .child(branch_button(OnboardingBranch::Existing, "我已有游戏文件"))
                .child(branch_button(OnboardingBranch::New, "我未下载过游戏")),
        );
        match branch {
            None => {
                section = section.child(hint(t, "先选择一种情况，启动台会按对应流程继续。"));
            }
            Some(OnboardingBranch::Existing) => {
                section = section.child(paragraph(
                    t,
                    "选择包含游戏主程序的目录；如果选的是外层目录，启动台会自动找到 Wuthering Waves Game 子目录。",
                ));
            }
            Some(OnboardingBranch::New) => {
                section = section.child(paragraph(
                    t,
                    if cfg!(windows) {
                        "选择一个已存在的空目录作为下载目标；进入启动台后再下载游戏。Windows 会在游戏本体就绪后检查运行环境。"
                    } else {
                        "选择一个已存在的空目录作为下载目标；进入启动台后再下载游戏。Linux 运行环境会在游戏本体就绪后安装。"
                    },
                ));
            }
        }
        if !saved.is_empty() && picked.is_none() {
            section = section.child(
                div()
                    .font_family(crate::app::data_font())
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .child(format!("当前保存：{saved}")),
            );
        }
        if let Some(picked) = &picked {
            section = section.child(
                div()
                    .rounded(px(12.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(t.border_soft)
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(t.text_faint)
                            .child("浏览选择"),
                    )
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(11.))
                            .text_color(t.text_secondary)
                            .child(picked.clone()),
                    ),
            );
        }
        if branch == Some(OnboardingBranch::Existing)
            && let Some(candidate) = &candidate
            && let Some(resolved) = resolved_game_dir(candidate)
        {
            section = section.child(check_copy(
                t,
                format!("已找到游戏主程序：{}", resolved.display()),
            ));
        }
        section = section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-pick-dir",
                        if pick_busy {
                            "正在打开选择器…"
                        } else {
                            "浏览…"
                        },
                        ButtonKind::Outline,
                        t,
                        locked,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_onboarding_dir_picker(cx);
                        }),
                    ))
                    .when(pick_busy, |row| {
                        row.child(hint(t, "请在弹出的窗口中选择目录"))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("手动输入路径（也可直接粘贴）"),
                    )
                    .child(
                        div()
                            .rounded(px(12.))
                            .bg(t.input)
                            .border_1()
                            .border_color(t.border)
                            .px(px(10.))
                            .py(px(6.))
                            .child(
                                Input::new(&self.onboarding_input)
                                    .id("onboarding-dir-input")
                                    .w_full(),
                            ),
                    ),
            );
        if !manual.is_empty() {
            section = section.child(hint(
                t,
                format!(
                    "将使用手动输入的路径：{}",
                    wallpaper::resolve_user_path(&manual).display()
                ),
            ));
        }
        section.into_any_element()
    }
}
