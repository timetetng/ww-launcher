use gpui_kit::prelude::*;
use gpui_kit::{ClickEvent, FontWeight, div, px};

use crate::app::{LauncherView, TIER_LABELS};
use crate::components::{
    ButtonKind, card, icon_text_button, progress_bar, section_title, segmented_option,
    small_button, soft_card, tag,
};
use crate::icons::{AppIcon, icon};
use crate::theme::Palette;

const TIER_META: [(&str, &str, &str); 3] = [
    ("SD", "流畅", "预计 26.4 GB"),
    ("HD", "高清", "预计 42.8 GB"),
    ("UHD", "极致", "预计 68.2 GB"),
];

impl LauncherView {
    pub(crate) fn render_install(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let native = cfg!(windows);
        let setup = self.setup.as_ref();
        let proton_ok = native || setup.is_some_and(|s| s.proton_dir.is_some());
        let prefix_ok = setup.is_some_and(|s| s.prefix_ready);
        let game_ok = setup.is_some_and(|s| s.game_exists);
        let exe_ok = setup.is_some_and(|s| s.game_exe_exists);
        let proton_label = if native {
            "原生运行环境"
        } else {
            "dwproton 运行时"
        };
        let proton_path = if native {
            "Windows 原生启动，无需额外运行时".into()
        } else {
            setup
                .and_then(|s| s.proton_dir.as_ref().map(|p| p.display().to_string()))
                .or_else(|| setup.and_then(|s| s.proton_version.clone()))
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
                .map(|s| s.prefix_dir.display().to_string())
                .unwrap_or_else(|| "尚未配置 prefix".into())
        };
        let game_dir = self
            .effective_path()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置".into());
        let progress = self.effective_progress();

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.))
                    .items_start()
                    .child(
                        card(t)
                            .flex_1()
                            .min_w(px(0.))
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                "运行环境检查",
                                if native {
                                    "Windows 直接运行游戏原生程序，无需额外运行环境"
                                } else {
                                    "由启动器直接管理 dwproton 与 prefix，不依赖外部脚本"
                                },
                            ))
                            .child(self.check_row(t, proton_label, &proton_path, proton_ok, setup.is_some()))
                            .child(self.check_row(t, prefix_label, &prefix_path, prefix_ok, setup.is_some()))
                            .child(self.check_row(t, "游戏目录", &game_dir, game_ok, self.effective_path().is_some()))
                            .child(self.check_row(t, "游戏主程序", "Client/Binaries/Win64/Client-Win64-Shipping.exe", exe_ok, self.effective_path().is_some()))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        icon_text_button(
                                            "setup-recheck",
                                            "重新检查",
                                            AppIcon::Refresh,
                                            ButtonKind::Tonal,
                                            t,
                                            self.setup_busy,
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.refresh_setup(cx);
                                            }),
                                        ),
                                    )
                                    .child(
                                        small_button(
                                            "setup-edit-dir",
                                            "修改游戏目录",
                                            ButtonKind::Outline,
                                            t,
                                            false,
                                            cx.listener(|this, _: &ClickEvent, window, cx| {
                                                this.open_game_dir_editor(window, cx);
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(
                        card(t)
                            .w(px(330.))
                            .p(px(20.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(section_title(
                                t,
                                if native { "环境检查" } else { "一键安装" },
                                if native {
                                    "校验游戏目录与主程序，无需下载运行环境"
                                } else {
                                    "由启动器下载 dwproton、初始化 prefix 并配置图形组件"
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .line_height(px(20.))
                                    .text_color(t.text_secondary)
                                    .child(if native {
                                        "Windows 使用游戏本体自带程序运行，不需要安装 Proton、Wine prefix 或图形组件。"
                                    } else {
                                        "下载并校验 dwproton，初始化 Wine prefix，配置 DXVK、VKD3D、字体与 NGX。不会自动调用 sudo 或系统包管理器。"
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div().flex().child(icon_text_button(
                                            "setup-run",
                                            if self.setup_running {
                                                "正在检查…"
                                            } else if native {
                                                "检查运行环境"
                                            } else {
                                                "安装运行环境"
                                            },
                                            if self.setup_running {
                                                AppIcon::Refresh
                                            } else {
                                                AppIcon::Terminal
                                            },
                                            ButtonKind::Filled,
                                            t,
                                            self.setup_running || self.backend.is_none(),
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.ask_setup_run(cx);
                                            }),
                                        )),
                                    ),
                            )
                            .when(self.setup_running, |panel| {
                                let setup_label = progress
                                    .as_ref()
                                    .map(|progress| self.progress_title(progress))
                                    .unwrap_or_else(|| {
                                        if native {
                                            "正在检查 Windows 运行环境".into()
                                        } else {
                                            "正在安装 Linux 运行环境".into()
                                        }
                                    });
                                panel
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(t.accent)
                                            .child(setup_label),
                                    )
                                    .child(progress_bar(
                                        t,
                                        progress.as_ref(),
                                        self.wave_phase,
                                        self.progress_style(),
                                        self.wave_motion_allowed(),
                                        true,
                                        false,
                                    ))
                            })
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child(if proton_ok && prefix_ok && exe_ok {
                                        "环境已就绪，可以直接启动游戏。"
                                    } else {
                                        "完成后回到首页点击「进入游戏」。"
                                    }),
                            ),
                    ),
            )
            .child(self.render_resources(t, cx))
            .child(self.render_game_card(t, cx))
    }

    pub(crate) fn render_game_card(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let setup = self.setup.as_ref();
        let game_exists = setup.is_some_and(|s| s.game_exists);
        let game_dir = setup
            .and_then(|s| s.game_dir.clone())
            .or_else(|| self.effective_path())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "尚未设置游戏目录".into());
        let busy =
            self.game_job.is_some() || self.backend.is_none() || self.effective_path().is_none();
        let progress = self.effective_progress();
        let progress_style = self.progress_style();
        let progress_animate = self.wave_motion_allowed();
        let progress_phase = self.wave_phase;
        let server_buttons = self.servers.iter().enumerate().map(|(index, server)| {
            segmented_option(
                "dl-server",
                server.name,
                self.download_server == index,
                t,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.download_server = index;
                    cx.notify();
                }),
            )
        });
        let tier_buttons = TIER_LABELS.iter().enumerate().map(|(index, (key, name))| {
            segmented_option(
                "dl-tier",
                format!("{key} {name}"),
                self.download_tier == index,
                t,
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.download_tier = index;
                    cx.notify();
                }),
            )
        });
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
                    .child(section_title(
                        t,
                        "游戏本体",
                        "通过 ww-manager download / sync 安装与校验",
                    ))
                    .child(if game_exists {
                        tag(t, "已检测到游戏", t.success)
                    } else {
                        tag(t, "未检测到游戏", t.gold)
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(7.))
                    .child(icon(AppIcon::Folder, 13., t.text_muted))
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(11.5))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(game_dir),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(20.))
                    .text_color(t.text_secondary)
                    .child(if game_exists {
                        "可下载缺失资源、校验并修复损坏文件，或在版本更新后校验新版本。"
                    } else {
                        "本地尚未检测到完整游戏。选择服务器与初始画质档位后，通过 ww-manager 下载游戏本体和资源包。"
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child("服务器"),
                            )
                            .children(server_buttons),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child("画质"),
                            )
                            .children(tier_buttons),
                    ),
            )
            .when_some(self.game_job.clone(), |panel, label| {
                panel
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(t.accent)
                            .child(label),
                    )
                    .child(progress_bar(
                        t,
                        progress.as_ref(),
                        progress_phase,
                        progress_style,
                        progress_animate,
                        true,
                        false,
                    ))
            })
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(icon_text_button(
                        "game-download",
                        if self.game_job.is_some() {
                            "处理中…"
                        } else {
                            "下载并安装游戏"
                        },
                        AppIcon::Download,
                        ButtonKind::Filled,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.ask_download_game(cx);
                        }),
                    ))
                    .child(small_button(
                        "game-sync",
                        "校验并修复文件",
                        ButtonKind::Tonal,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_sync(false, false, cx);
                        }),
                    ))
                    .child(small_button(
                        "game-rehash",
                        "强制重新校验",
                        ButtonKind::Outline,
                        t,
                        busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_sync(false, true, cx);
                        }),
                    )),
            )
    }

    pub(crate) fn check_row(
        &self,
        t: Palette,
        label: &'static str,
        value: &str,
        ok: bool,
        known: bool,
    ) -> impl IntoElement {
        soft_card(t)
            .px(px(14.))
            .py(px(10.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .size(px(24.))
                    .rounded_full()
                    .bg(if !known {
                        t.secondary_container
                    } else if ok {
                        t.success.opacity(0.2)
                    } else {
                        t.error_container
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(
                        if !known {
                            AppIcon::Info
                        } else if ok {
                            AppIcon::Check
                        } else {
                            AppIcon::Warning
                        },
                        13.,
                        if known && ok {
                            t.success
                        } else if known {
                            t.error
                        } else {
                            t.text_muted
                        },
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child(label),
                    )
                    .child(
                        div()
                            .font_family(crate::app::data_font())
                            .text_size(px(10.5))
                            .text_color(t.text_muted)
                            .child(value.to_string()),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(if known && ok { t.success } else { t.text_faint })
                    .child(if !known {
                        "等待检查"
                    } else if ok {
                        "就绪"
                    } else {
                        "缺失"
                    }),
            )
    }

    pub(crate) fn render_resources(&self, t: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<(String, String, bool, bool)> = TIER_META
            .iter()
            .map(|(key, _, _)| {
                let row = self.resources.as_ref().and_then(|resources| {
                    resources
                        .iter()
                        .find(|row| row.tier.eq_ignore_ascii_case(key))
                });
                match row {
                    Some(row) => (
                        row.tier.clone(),
                        row.state_label().to_string(),
                        row.present,
                        row.active,
                    ),
                    None if self.resources.is_some() => {
                        ((*key).to_string(), "未安装".to_string(), false, false)
                    }
                    None => ((*key).to_string(), "未读取".to_string(), false, false),
                }
            })
            .collect();
        let has_path = self.effective_path().is_some();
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
                    .child(section_title(
                        t,
                        "画质资源包",
                        "resource list / install / use / remove",
                    ))
                    .child(small_button(
                        "resources-refresh",
                        "刷新资源",
                        ButtonKind::Outline,
                        t,
                        self.resources_busy || !has_path,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.refresh_resources(cx);
                        }),
                    )),
            )
            .when(!has_path, |panel| {
                panel.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(t.text_muted)
                        .child("请先在上方或设置中设置游戏目录，再读取画质资源。"),
                )
            })
            .children(rows.into_iter().enumerate().map(
                |(index, (tier, state, present, active))| {
                    let meta = TIER_META.get(index).copied().unwrap_or(("?", "画质", ""));
                    let _ = present;
                    self.resource_row(t, tier, state, meta, active, cx)
                },
            ))
    }

    pub(crate) fn resource_row(
        &self,
        t: Palette,
        tier: String,
        state: String,
        meta: (&str, &str, &str),
        active: bool,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let tier = tier.as_str();
        let state = state.as_str();
        let (key, name, size) = meta;
        let works = self.tier_busy.as_deref() == Some(tier);
        let busy = self.tier_busy.is_some();
        let installed = state == "已安装";
        let state_color = if active {
            t.accent
        } else if installed {
            t.success
        } else if state == "未读取" {
            t.text_faint
        } else {
            t.gold
        };
        let tier_owned = tier.to_string();
        soft_card(t)
            .px(px(16.))
            .py(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(52.))
                            .h(px(52.))
                            .rounded(px(16.))
                            .bg(if active {
                                t.selected
                            } else {
                                t.secondary_container
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .font_family(crate::app::data_font())
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(if active { t.accent } else { t.text_secondary })
                                    .child(key.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(name.to_string()),
                                    )
                                    .child(tag(t, state.to_string(), state_color))
                                    .when(active, |row| row.child(tag(t, "使用中", t.accent))),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(t.text_faint)
                                    .child(format!("{size} · 画质资源 {tier}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .when(works, |actions| {
                                actions.child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(t.accent)
                                        .child("处理中…"),
                                )
                            })
                            .when(!works && !installed, |actions| {
                                let install_label = match state {
                                    "未完成" => "继续安装",
                                    "待校验" => "校验并修复",
                                    _ => "下载并安装",
                                };
                                actions.child(small_button(
                                    format!("tier-install-{tier}"),
                                    install_label,
                                    ButtonKind::Tonal,
                                    t,
                                    busy || self.effective_path().is_none(),
                                    cx.listener(move |this, _: &ClickEvent, _, cx| {
                                        this.ask_install_tier(&tier_owned, cx);
                                    }),
                                ))
                            })
                            .when(!works && installed && !active, |actions| {
                                let use_tier = tier.to_string();
                                let remove_tier = tier.to_string();
                                actions
                                    .child(small_button(
                                        format!("tier-use-{tier}"),
                                        "切换到该档位",
                                        ButtonKind::Filled,
                                        t,
                                        busy || self.effective_path().is_none(),
                                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.use_tier(&use_tier, cx);
                                        }),
                                    ))
                                    .child(small_button(
                                        format!("tier-remove-{tier}"),
                                        "移除",
                                        ButtonKind::Danger,
                                        t,
                                        busy,
                                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                                            this.ask_remove_tier(&remove_tier, cx);
                                        }),
                                    ))
                            }),
                    ),
            )
    }
}
