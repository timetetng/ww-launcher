use std::process::Stdio;
use std::thread;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, FontWeight, ObjectFit, div, img, px};

use crate::app::{LauncherUpdateInfo, LauncherView, UiMessage, asset};
use crate::release::{PROFILE_URL, RELEASES_URL, REPO_URL, fetch_latest_release_tag};

const REPO_LABEL: &str = "timetetng/ww-launcher";
const AUTHOR: &str = "Xingjian · timetetng";
use crate::components::{
    ButtonKind, card, hline, icon_button, icon_text_button, mono, section_title, tag,
};
use crate::icons::{AppIcon, icon};
use crate::theme::Palette;

fn about_row(
    t: Palette,
    label: &'static str,
    value: impl Into<gpui_kit::SharedString>,
    control: Option<AnyElement>,
) -> gpui_kit::Div {
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(14.))
        .bg(t.soft_bg)
        .border_1()
        .border_color(t.border_soft)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(t.text_muted)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text)
                        .child(value.into()),
                ),
        );
    if let Some(control) = control {
        row = row.child(control);
    }
    row
}

impl LauncherView {
    pub fn check_launcher_update(&mut self, cx: &mut Context<Self>) {
        if self.launcher_update_busy {
            return;
        }
        self.launcher_update_busy = true;
        self.launcher_update = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = fetch_latest_release_tag();
            let _ = tx.send(UiMessage::LauncherUpdate(result));
        });
        cx.notify();
    }

    fn open_external(&mut self, url: &'static str, cx: &mut Context<Self>) {
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(url)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开链接：{error}"));
            cx.notify();
        }
    }

    pub(crate) fn render_about_settings(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let version = env!("CARGO_PKG_VERSION");
        let logo = div()
            .relative()
            .size(px(56.))
            .rounded(px(18.))
            .bg(t.primary_container)
            .flex()
            .items_center()
            .justify_center()
            .child(icon(AppIcon::Orbit, 52., t.accent).absolute().inset_0())
            .child(icon(AppIcon::Star, 30., t.gold));

        let avatar = div()
            .id("about-author-avatar")
            .size(px(38.))
            .rounded_full()
            .overflow_hidden()
            .cursor_pointer()
            .border_1()
            .border_color(t.border)
            .hover(move |style| style.border_color(t.accent))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.open_external(PROFILE_URL, cx);
            }))
            .child(
                img(asset("brand/author-avatar.png"))
                    .size(px(38.))
                    .object_fit(ObjectFit::Cover),
            );

        let update_available =
            matches!(self.launcher_update, Some(LauncherUpdateInfo::Available(_)));
        let (status_text, status_color) = if self.launcher_update_busy {
            ("正在检查更新…".to_string(), t.text_muted)
        } else {
            match &self.launcher_update {
                None => (
                    "尚未检查。点击右侧按钮读取 GitHub Releases latest 并比对版本号。".to_string(),
                    t.text_muted,
                ),
                Some(LauncherUpdateInfo::UpToDate(tag)) => {
                    (format!("已是最新版本（{tag}）"), t.success)
                }
                Some(LauncherUpdateInfo::Available(tag)) => {
                    (format!("发现新版本 {tag}（当前 v{version}）"), t.accent)
                }
                Some(LauncherUpdateInfo::Failed(error)) => (format!("检查失败：{error}"), t.error),
            }
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .w_full()
            .child(
                card(t)
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(16.))
                            .child(logo)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .text_size(px(22.))
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(t.text)
                                                    .child("潮汐驾驶台"),
                                            )
                                            .child(tag(t, format!("v{version}"), t.accent)),
                                    )
                                    .child(mono("ww-launcher", 12., t.text_secondary))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(t.text_muted)
                                            .child(
                                                "《鸣潮》Linux 桌面启动器，基于 GPUI 构建、对接 ww-manager 后端，负责三服切换、运行环境安装、资源校验与游戏更新。",
                                            ),
                                    ),
                            ),
                    )
                    .child(hline(t))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.))
                            .child(about_row(t, "项目名称", "潮汐驾驶台（ww-launcher）", None))
                            .child(about_row(t, "版本", format!("v{version}"), None))
                            .child(about_row(
                                t,
                                "作者",
                                AUTHOR,
                                Some(avatar.into_any_element()),
                            ))
                            .child(about_row(
                                t,
                                "GitHub 仓库",
                                REPO_LABEL,
                                Some(
                                    icon_button(
                                        "about-github",
                                        AppIcon::Github,
                                        18.,
                                        t,
                                        t.chip_hover,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.open_external(REPO_URL, cx);
                                        }),
                                    )
                                    .into_any_element(),
                                ),
                            )),
                    ),
            )
            .child(
                card(t)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(section_title(
                        t,
                        "启动器更新",
                        "从 GitHub Releases latest 检查 ww-launcher 新版本",
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(
                                        div()
                                            .text_size(px(13.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(t.text)
                                            .child(format!("当前版本 v{version}")),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(status_color)
                                            .child(status_text),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .when(update_available, |row| {
                                        row.child(icon_text_button(
                                            "about-view-release",
                                            "查看 Release",
                                            AppIcon::Download,
                                            ButtonKind::Filled,
                                            t,
                                            false,
                                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                                this.open_external(RELEASES_URL, cx);
                                            }),
                                        ))
                                    })
                                    .child(icon_text_button(
                                        "about-check-update",
                                        "检查更新",
                                        AppIcon::Refresh,
                                        ButtonKind::Tonal,
                                        t,
                                        self.launcher_update_busy,
                                        cx.listener(|this, _: &ClickEvent, _, cx| {
                                            this.check_launcher_update(cx);
                                        }),
                                    )),
                            ),
                    ),
            )
    }
}
