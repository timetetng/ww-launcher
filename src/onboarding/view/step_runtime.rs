use super::*;

impl LauncherView {
    pub(super) fn render_onboarding_runtime(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let native = cfg!(windows);
        let setup = self.setup.as_ref();
        let proton_ok = native || setup.is_some_and(|setup| setup.proton_dir.is_some());
        let prefix_ok = setup.is_some_and(|setup| setup.prefix_ready);
        let game_ok = setup.is_some_and(|setup| setup.game_exists);
        let exe_ok = setup.is_some_and(|setup| setup.game_exe_exists);
        let proton_label = if native {
            "原生运行环境"
        } else {
            "dwproton 运行时"
        };
        let proton_path = if native {
            "Windows 原生启动，无需额外运行时".into()
        } else {
            setup
                .and_then(|setup| {
                    setup
                        .proton_dir
                        .as_ref()
                        .map(|path| path.display().to_string())
                })
                .or_else(|| setup.and_then(|setup| setup.proton_version.clone()))
                .unwrap_or_else(|| "尚未安装 dwproton".into())
        };
        let prefix_label = if native {
            "启动依赖"
        } else {
            "Wine prefix 与 DLL"
        };
        let prefix_path = if native {
            "Windows 原生启动，无需 prefix 与 DLL".into()
        } else {
            setup
                .map(|setup| setup.prefix_dir.display().to_string())
                .unwrap_or_else(|| "尚未配置 prefix".into())
        };
        let game_dir = setup
            .and_then(|setup| setup.game_dir.clone())
            .or_else(|| self.effective_path())
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());
        let running = self.setup_running;
        let locked = self.onboarding_locked();
        let ready = proton_ok && prefix_ok;
        let progress = self.effective_progress();
        let progress_label = progress
            .as_ref()
            .map(|progress| self.progress_title(progress))
            .unwrap_or_else(|| {
                if native {
                    "正在检查 Windows 运行环境".into()
                } else {
                    "正在安装 Linux 运行环境".into()
                }
            });
        let live_note = if running {
            self.last_log.clone().unwrap_or_default()
        } else {
            String::new()
        };

        let mut section = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("运行环境检查"),
            )
            .child(self.check_row(t, proton_label, &proton_path, proton_ok, setup.is_some()))
            .child(self.check_row(t, prefix_label, &prefix_path, prefix_ok, setup.is_some()))
            .child(self.check_row(t, "游戏目录", &game_dir, game_ok, setup.is_some()))
            .child(self.check_row(
                t,
                "游戏主程序",
                "Client/Binaries/Win64/Client-Win64-Shipping.exe",
                exe_ok,
                setup.is_some(),
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-runtime-recheck",
                        "重新检查",
                        ButtonKind::Outline,
                        t,
                        self.setup_busy || running,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.refresh_setup(cx);
                        }),
                    ))
                    .child(small_button(
                        "onboarding-runtime-edit-dir",
                        "修改游戏目录",
                        ButtonKind::Outline,
                        t,
                        running,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.onboarding.step = 1;
                            this.onboarding.error = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(hline(t))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child(if native { "环境检查" } else { "一键安装" }),
            )
            .child(paragraph(
                t,
                if native {
                    "Windows 使用游戏本体自带程序运行，不需要安装 Proton、Wine prefix 或图形组件。"
                } else {
                    "由启动器下载并校验 dwproton，初始化 Wine prefix，配置 DXVK、VKD3D、字体与 NGX。不会自动调用 sudo 或系统包管理器。"
                },
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-runtime-install",
                        if running {
                            "正在检查…"
                        } else if ready || native {
                            "检查运行环境"
                        } else {
                            "安装运行环境"
                        },
                        ButtonKind::Filled,
                        t,
                        locked || self.backend.is_none(),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_setup(cx);
                        }),
                    ))
                    .when(running, |row| {
                        row.child(small_button(
                            "onboarding-runtime-cancel",
                            "取消安装",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.cancel_setup(cx);
                            }),
                        ))
                    }),
            );
        if running {
            section = section
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(t.accent)
                        .child(progress_label),
                )
                .child(progress_bar(
                    t,
                    progress.as_ref(),
                    self.wave_phase,
                    self.progress_style(),
                    self.wave_motion_allowed(),
                    true,
                    false,
                ));
            if !live_note.is_empty() {
                section = section.child(hint(t, live_note));
            }
        }
        section = section.child(hint(
            t,
            if ready && exe_ok {
                "环境已就绪，可以直接启动游戏。"
            } else if ready {
                "运行环境已就绪，但还需要有效的游戏目录与主程序。"
            } else {
                "安装完成后即可启动游戏。"
            },
        ));
        section.into_any_element()
    }
}
