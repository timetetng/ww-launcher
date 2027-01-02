use super::*;

impl LauncherView {
    pub(crate) fn render_runtime_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let game_dir = self
            .effective_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());
        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(section_title(
                        t,
                        "启动与游戏目录",
                        "应用设置保存在本地 JSON，不会同步到云端",
                    ))
                    .child(
                        soft_card(t)
                            .px(px(14.))
                            .py(px(12.))
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text)
                                    .child("游戏目录"),
                            )
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(11.5))
                                    .text_color(t.text_secondary)
                                    .child(game_dir),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(8.))
                                    .child(small_button(
                                        "edit-game-dir",
                                        "选择游戏目录",
                                        ButtonKind::Tonal,
                                        t,
                                        false,
                                        cx.listener(|this, _: &ClickEvent, window, cx| {
                                            this.open_game_dir_editor(window, cx);
                                        }),
                                    ))
                                    .child(small_button(
                                        "open-install-from-settings",
                                        "打开安装引导",
                                        ButtonKind::Outline,
                                        t,
                                        false,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.navigate(Page::Install, cx);
                                        }),
                                    ))
                                    .when(self.effective_path().is_some(), |row| {
                                        row.child(small_button(
                                            "open-game-dir",
                                            "打开目录",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.open_game_dir(cx);
                                            }),
                                        ))
                                    }),
                            ),
                    )
                    .child(setting_row(
                        t,
                        "启动时打开",
                        "启动器打开后默认停留的页面",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .child(segmented_option(
                                "start-home",
                                "首页",
                                self.settings.start_page == "home",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.start_page = "home".into();
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            ))
                            .child(segmented_option(
                                "start-install",
                                "安装引导",
                                self.settings.start_page == "install",
                                t,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.settings.start_page = "install".into();
                                    let _ = this.settings.save();
                                    cx.notify();
                                }),
                            )),
                    )),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(section_title(
                        t,
                        "启动与运行环境",
                        if cfg!(windows) {
                            "原生启动、自定义命令、画质与环境变量"
                        } else {
                            "内建 dwproton 启动、自定义命令、画质与环境变量"
                        },
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-launch-command",
                        "自定义启动命令",
                        if cfg!(windows) {
                            "留空使用游戏原生程序启动"
                        } else {
                            "留空使用内建 dwproton 启动"
                        },
                        MetaField::LaunchCommand,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-proton-version",
                        "dwproton 版本",
                        if cfg!(windows) {
                            "Windows 原生启动不使用此项"
                        } else {
                            "具体版本号或 latest"
                        },
                        MetaField::ProtonVersion,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-proton-dir",
                        "dwproton 目录",
                        if cfg!(windows) {
                            "Windows 原生启动不使用此项"
                        } else {
                            "可选：直接指定已解压的运行时目录"
                        },
                        MetaField::ProtonDir,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-prefix-path",
                        "Prefix 路径",
                        if cfg!(windows) {
                            "Windows 原生启动不使用此项"
                        } else {
                            "可选：留空使用 $WW_LINUX_HOME/prefix"
                        },
                        MetaField::PrefixPath,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-resolution",
                        "分辨率",
                        "例如 1920x1080，留空由游戏决定",
                        MetaField::Resolution,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-extra-args",
                        "额外游戏参数",
                        "追加给游戏可执行文件的参数",
                        MetaField::ExtraArgs,
                        cx,
                    ))
                    .child(self.runtime_meta_row(
                        t,
                        "meta-env-vars",
                        "自定义环境变量",
                        "KEY=VALUE，可用换行或分号分隔多条",
                        MetaField::EnvVars,
                        cx,
                    )),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(section_title(
                        t,
                        "图形与性能",
                        if cfg!(windows) {
                            "Windows 原生启动下 GameMode、Gamescope 与 MangoHud 不生效"
                        } else {
                            "帧率、GameMode、Gamescope 与全屏参数"
                        },
                    ))
                    .child(setting_row(
                        t,
                        "帧率显示",
                        if cfg!(windows) {
                            "Windows 暂不支持 MangoHud 帧率叠加"
                        } else {
                            "使用 MangoHud，缺失时回退到 DXVK_HUD=fps"
                        },
                        toggle_switch(
                            "toggle-fps",
                            self.settings.fps_overlay,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.fps_overlay = !settings.fps_overlay;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "GameMode",
                        if cfg!(windows) {
                            "Windows 原生启动不支持 GameMode"
                        } else {
                            "通过 gamemoderun 调整 CPU 调度策略"
                        },
                        toggle_switch(
                            "toggle-gamemode",
                            self.settings.gamemode,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.gamemode = !settings.gamemode;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "Gamescope",
                        "使用 gamescope 封装全屏窗口（-W 1920 -H 1080 -f -F fsr）",
                        toggle_switch(
                            "toggle-gamescope",
                            self.settings.gamescope,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.gamescope = !settings.gamescope;
                                });
                            }),
                        ),
                    ))
                    .child(setting_row(
                        t,
                        "全屏启动",
                        "向游戏追加 -fullscreen 参数",
                        toggle_switch(
                            "toggle-fullscreen",
                            self.settings.fullscreen,
                            t,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.set_setting(cx, |settings| {
                                    settings.fullscreen = !settings.fullscreen;
                                });
                            }),
                        ),
                    )),
            )
    }
}
