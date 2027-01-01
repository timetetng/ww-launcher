use std::process::Stdio;
use std::thread;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, ClickEvent, FontWeight, ObjectFit, div, img, px};

use crate::app::{LauncherUpdateInfo, LauncherView, UiMessage, asset};
use crate::components::{
    ButtonKind, card, hline, icon_button, icon_text_button, mono, section_title, tag,
};
use crate::icons::{AppIcon, icon};
use crate::theme::Palette;

pub const REPO_URL: &str = "https://github.com/timetetng/ww-launcher";
pub const RELEASES_URL: &str = "https://github.com/timetetng/ww-launcher/releases/latest";
pub const PROFILE_URL: &str = "https://github.com/timetetng";
const LATEST_RELEASE_URL: &str = "https://github.com/timetetng/ww-launcher/releases/latest";

const REPO_LABEL: &str = "timetetng/ww-launcher";
const AUTHOR: &str = "Xingjian · timetetng";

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

fn version_numbers(version: &str) -> Vec<u64> {
    let trimmed = version.trim().trim_start_matches(['v', 'V']);
    let head = trimmed
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .next()
        .unwrap_or("");
    head.split('.')
        .filter_map(|part| part.parse::<u64>().ok())
        .collect()
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let latest = version_numbers(latest);
    let current = version_numbers(current);
    for index in 0..latest.len().max(current.len()) {
        let left = latest.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

fn parse_release_tag(path: &str) -> Option<String> {
    let rest = path.split_once("/releases/tag/")?.1;
    let tag = rest.split('/').next().unwrap_or(rest);
    (!tag.is_empty()).then(|| tag.to_string())
}

pub fn fetch_latest_release_tag() -> Result<String, String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(concat!("ww-launcher/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| format!("初始化网络客户端失败：{error}"))?;
    let response = client
        .get(LATEST_RELEASE_URL)
        .send()
        .map_err(|error| format!("请求 GitHub 失败：{error}"))?;
    let status = response.status();
    if status.as_u16() == 404 {
        return Err("GitHub 仓库或 Release 尚未发布".into());
    }
    if !status.is_success() {
        return Err(format!("GitHub 返回 {status}"));
    }
    parse_release_tag(response.url().path())
        .ok_or_else(|| "GitHub 最新 Release 地址里没有版本 tag".to_string())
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

#[cfg(test)]
mod tests {
    use super::{is_newer_version, parse_release_tag};

    #[test]
    fn parses_release_tag_from_redirect_path() {
        assert_eq!(
            parse_release_tag("/timetetng/ww-launcher/releases/tag/v0.2.1").as_deref(),
            Some("v0.2.1")
        );
        assert_eq!(
            parse_release_tag("/timetetng/ww-launcher/releases/tag/v0.2.1/").as_deref(),
            Some("v0.2.1")
        );
        assert!(parse_release_tag("/timetetng/ww-launcher/releases").is_none());
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer_version("v0.2.0", "0.1.0"));
        assert!(is_newer_version("0.1.1", "0.1.0"));
        assert!(!is_newer_version("v0.1.0", "0.1.0"));
        assert!(!is_newer_version("v0.1.0-beta", "0.1.0"));
    }

    #[test]
    #[ignore]
    fn github_latest_smoke() {
        eprintln!("{:?}", super::fetch_latest_release_tag());
    }
}
