use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;

use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::*;
use gpui_kit::{ClickEvent, FontWeight, Hsla, ObjectFit, Window, div, img, px};
use ww_launcher::backend::BackendConfig;
use ww_launcher::managed;

use crate::app::{LauncherView, Modal, Page, ProgressView, UiMessage};
use crate::components::{ButtonKind, card, hline, progress_bar, segmented_option, small_button};
use crate::icons::{AppIcon, icon};
use crate::model::format_bytes;
use crate::ops;
use crate::runtime;
use crate::theme::{Palette, parse_hex_color};
use crate::wallpaper;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnboardingBranch {
    Existing,
    New,
}

#[derive(Clone, Debug, Default)]
pub struct OnboardingState {
    pub step: u8,
    pub branch: Option<OnboardingBranch>,
    pub picked_dir: Option<String>,
    pub use_picked: bool,
    pub note: String,
    pub error: Option<String>,
}

fn rgb_hsla(rgb: [u8; 3]) -> Hsla {
    Hsla::from(gpui_kit::rgba(
        ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | 0xFF,
    ))
}

fn resolved_game_dir(path: &Path) -> Option<PathBuf> {
    if runtime::game_exe(path).is_file() {
        return Some(path.to_path_buf());
    }
    let nested = path.join("Wuthering Waves Game");
    if runtime::game_exe(&nested).is_file() {
        return Some(nested);
    }
    None
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn ww_manager_config_path(home: &Path) -> PathBuf {
    home.join(".config").join("ww_manager").join("config.json")
}

fn parse_ww_manager_default_path(text: &str) -> Option<PathBuf> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let raw = value.get("default_path")?.as_str()?.trim();
    (!raw.is_empty()).then(|| wallpaper::resolve_user_path(raw))
}

fn ww_manager_recorded_game_dir() -> Option<PathBuf> {
    let home = home_dir()?;
    let text = fs::read_to_string(ww_manager_config_path(&home)).ok()?;
    parse_ww_manager_default_path(&text)
}

fn default_game_dir_path(home: &Path) -> PathBuf {
    home.join("Games").join("WutheringWaves")
}

fn step_chip(
    t: Palette,
    index: usize,
    label: &'static str,
    active: bool,
    done: bool,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(6.))
        .rounded_full()
        .bg(if active {
            t.primary_container
        } else {
            t.surface_dim
        })
        .border_1()
        .border_color(if active {
            t.accent.opacity(0.5)
        } else {
            t.border_soft
        })
        .when(done, |chip| chip.opacity(0.82))
        .child(
            div()
                .size(px(18.))
                .rounded_full()
                .bg(if done {
                    t.accent
                } else if active {
                    t.primary_container
                } else {
                    t.secondary_container
                })
                .flex()
                .items_center()
                .justify_center()
                .child(if done {
                    icon(AppIcon::Check, 11., t.on_accent).into_any_element()
                } else {
                    div()
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(if active {
                            t.on_primary_container
                        } else {
                            t.text_muted
                        })
                        .child((index + 1).to_string())
                        .into_any_element()
                }),
        )
        .child(
            div()
                .text_size(px(11.5))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if active { t.text } else { t.text_muted })
                .child(label),
        )
}

fn check_copy(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(8.))
        .rounded(px(12.))
        .bg(t.surface_dim)
        .border_1()
        .border_color(t.border_soft)
        .px(px(12.))
        .py(px(10.))
        .child(icon(AppIcon::Check, 14., t.success))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(t.text_secondary)
                .child(text.into()),
        )
}

fn paragraph(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .text_size(px(12.5))
        .line_height(px(19.))
        .text_color(t.text_secondary)
        .child(text.into())
}

fn hint(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .text_size(px(11.5))
        .line_height(px(18.))
        .text_color(t.text_muted)
        .child(text.into())
}

fn inline_warning(t: Palette, text: impl Into<String>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(px(7.))
        .child(icon(AppIcon::Warning, 14., t.error))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(11.5))
                .line_height(px(18.))
                .text_color(t.error)
                .child(text.into()),
        )
}

impl LauncherView {
    pub fn onboarding_locked(&self) -> bool {
        self.backend_install_running
            || self.onboarding_pick_busy
            || self.wallpaper_busy
            || self.wallpaper_pick_busy
            || self.setup_running
            || self.tool_updating
    }

    fn onboarding_default_game_dir(&self) -> Option<PathBuf> {
        let saved = self.settings.game_dir.trim();
        if !saved.is_empty() {
            return Some(wallpaper::resolve_user_path(saved));
        }
        if let Some(recorded) = ww_manager_recorded_game_dir() {
            return Some(recorded);
        }
        if let Some(configured) = self
            .config
            .as_ref()
            .and_then(|snapshot| snapshot.value("default_path"))
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            return Some(wallpaper::resolve_user_path(configured));
        }
        let home = home_dir()?;
        let fallback = default_game_dir_path(&home);
        let candidates = [
            fallback.clone(),
            home.join("Wuthering Waves"),
            home.join("Games").join("Wuthering Waves"),
        ];
        if let Some(found) = candidates
            .iter()
            .find(|candidate| resolved_game_dir(candidate).is_some())
        {
            return Some(found.clone());
        }
        Some(fallback)
    }

    pub fn maybe_open_onboarding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.onboarding_dismissed || !matches!(self.modal, Modal::None) {
            return;
        }
        let dir_valid = self
            .effective_path()
            .is_some_and(|path| resolved_game_dir(&path).is_some() || path.is_dir());
        if self.backend.is_some() && dir_valid {
            return;
        }
        let mut state = OnboardingState::default();
        let default_dir = self.onboarding_default_game_dir();
        if let Some(path) = &default_dir
            && resolved_game_dir(path).is_some()
        {
            state.branch = Some(OnboardingBranch::Existing);
        }
        let prefill = default_dir
            .as_ref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.onboarding = state;
        self.onboarding_input.update(cx, |input, cx| {
            input.set_value(prefill, window, cx);
        });
        self.modal = Modal::Onboarding;
        cx.notify();
    }

    pub fn dismiss_onboarding(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_locked() {
            return;
        }
        self.onboarding_dismissed = true;
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn start_backend_install(&mut self, cx: &mut Context<Self>) {
        if self.backend_install_running {
            return;
        }
        self.backend_install_running = true;
        self.backend_install_cancel.store(false, Ordering::SeqCst);
        self.onboarding.error = None;
        self.onboarding.note = "正在准备下载 uv…".to_string();
        let tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let cancel = self.backend_install_cancel.clone();
        let config = managed::UpdateConfig::from_settings(
            &self.settings.update_channel,
            &self.settings.update_github_mirror,
            &self.settings.update_pypi_mirror,
        );
        thread::spawn(move || {
            let mut log = |level: &'static str, message: String| {
                let _ = log_tx.send(UiMessage::OnboardingBackendLog { level, message });
            };
            let result = managed::install(cancel.as_ref(), &config, &mut log);
            let _ = tx.send(UiMessage::OnboardingBackendDone(result));
        });
        cx.notify();
    }

    pub fn cancel_backend_install(&mut self, cx: &mut Context<Self>) {
        if !self.backend_install_running {
            return;
        }
        self.backend_install_cancel.store(true, Ordering::SeqCst);
        self.onboarding.note = "正在取消安装…".to_string();
        cx.notify();
    }

    pub fn start_onboarding_dir_picker(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_pick_busy || self.onboarding_locked() {
            return;
        }
        self.onboarding_pick_busy = true;
        self.onboarding.error = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = wallpaper::pick_dialog_with_title("directory", "选择《鸣潮》游戏目录");
            let _ = tx.send(UiMessage::OnboardingDirPicked(result));
        });
        cx.notify();
    }

    fn onboarding_dir_candidate(&self, cx: &Context<Self>) -> Option<PathBuf> {
        let input = self.onboarding_input.read(cx).value().trim().to_string();
        if self.onboarding.use_picked
            && let Some(picked) = &self.onboarding.picked_dir
        {
            return Some(PathBuf::from(picked));
        }
        if !input.is_empty() {
            return Some(wallpaper::resolve_user_path(&input));
        }
        if let Some(picked) = &self.onboarding.picked_dir {
            return Some(PathBuf::from(picked));
        }
        self.onboarding_default_game_dir()
    }

    pub fn onboarding_next(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_locked() {
            return;
        }
        self.onboarding.error = None;
        match self.onboarding.step {
            0 => {
                if self.backend.is_none() {
                    self.onboarding.error = Some("请先安装或连接 ww-manager 后端。".into());
                    cx.notify();
                    return;
                }
                if self.onboarding.branch.is_none() {
                    let candidate = self.onboarding_default_game_dir();
                    if candidate.as_deref().and_then(resolved_game_dir).is_some() {
                        self.onboarding.branch = Some(OnboardingBranch::Existing);
                    }
                }
                self.onboarding.step = 1;
            }
            1 => {
                let Some(branch) = self.onboarding.branch else {
                    self.onboarding.error = Some("先选择一种游戏文件情况，再继续。".into());
                    cx.notify();
                    return;
                };
                let Some(raw) = self.onboarding_dir_candidate(cx) else {
                    self.onboarding.error = Some("请选择或输入游戏目录。".into());
                    cx.notify();
                    return;
                };
                let dir = if branch == OnboardingBranch::Existing {
                    let Some(resolved) = resolved_game_dir(&raw) else {
                        self.onboarding.error = Some(
                            "这个目录里没有找到游戏主程序，请重新选择包含 Client/Binaries/Win64/Client-Win64-Shipping.exe 的目录。".into(),
                        );
                        cx.notify();
                        return;
                    };
                    resolved
                } else {
                    if !raw.is_dir()
                        && self
                            .onboarding_default_game_dir()
                            .is_some_and(|default| default == raw)
                    {
                        if let Err(error) = fs::create_dir_all(&raw) {
                            self.onboarding.error =
                                Some(format!("无法创建默认游戏目录 {}：{error}", raw.display()));
                            cx.notify();
                            return;
                        }
                    }
                    if !raw.is_dir() {
                        self.onboarding.error =
                            Some("请选择一个已经存在的目录作为下载目标。".into());
                        cx.notify();
                        return;
                    }
                    raw
                };
                let previous = self.settings.game_dir.clone();
                self.settings.game_dir = dir.to_string_lossy().into_owned();
                if let Err(error) = self.settings.save() {
                    self.settings.game_dir = previous;
                    self.onboarding.error = Some(error);
                    cx.notify();
                    return;
                }
                self.refresh_setup(cx);
                if self.backend.is_some() {
                    self.refresh_status(cx);
                }
                if branch == OnboardingBranch::Existing {
                    self.onboarding.step = 2;
                } else {
                    self.onboarding.step = 3;
                }
            }
            2 => {
                self.onboarding.step = 3;
            }
            3 => {
                self.onboarding_finish(cx);
                return;
            }
            _ => {}
        }
        cx.notify();
    }

    pub fn onboarding_back(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_locked() {
            return;
        }
        self.onboarding.error = None;
        match self.onboarding.step {
            3 => {
                if self.onboarding.branch == Some(OnboardingBranch::Existing) {
                    self.onboarding.step = 2;
                } else {
                    self.onboarding.step = 1;
                }
            }
            2 => self.onboarding.step = 1,
            1 => self.onboarding.step = 0,
            _ => {}
        }
        cx.notify();
    }

    pub fn onboarding_finish(&mut self, cx: &mut Context<Self>) {
        if self.onboarding_locked() {
            return;
        }
        self.onboarding_dismissed = true;
        self.modal = Modal::None;
        let target = if self.onboarding.branch == Some(OnboardingBranch::New)
            || self.settings.start_page == "install"
        {
            Page::Install
        } else {
            Page::Home
        };
        self.navigate(target, cx);
    }

    pub fn set_fixed_wallpaper(&mut self, key: &str, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        next.wallpaper_source = "official".into();
        next.wallpaper = Some(key.to_string());
        next.auto_rotate = false;
        if let Err(error) = next.save() {
            self.onboarding.error = Some(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.rebuild_wallpaper_pool(Some(key));
        self.idle_secs = 0;
        self.onboarding.error = None;
        cx.notify();
    }

    pub fn set_custom_fixed_wallpaper(&mut self, path: &Path, cx: &mut Context<Self>) {
        let key = format!("custom:{}", path.display());
        let mut next = self.settings.clone();
        next.wallpaper_source = "custom".into();
        next.wallpaper = Some(key.clone());
        next.auto_rotate = false;
        if let Err(error) = next.save() {
            self.onboarding.error = Some(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.custom_images = wallpaper::collect_custom_images(
            self.settings.custom_wallpaper_kind.as_deref(),
            self.settings.custom_wallpaper_path.as_deref(),
        );
        self.rebuild_wallpaper_pool(Some(&key));
        self.idle_secs = 0;
        self.onboarding.error = None;
        cx.notify();
    }

    pub fn onboarding_default_rotation(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        next.wallpaper_source = "official".into();
        next.wallpaper = None;
        next.auto_rotate = true;
        if let Err(error) = next.save() {
            self.onboarding.error = Some(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.rebuild_wallpaper_pool(None);
        self.idle_secs = 0;
        self.onboarding.error = None;
        cx.notify();
    }

    pub fn onboarding_custom_rotation(&mut self, cx: &mut Context<Self>) {
        if self.custom_images.is_empty() {
            self.onboarding.error = Some("还没有选择自定义壁纸的目录或图片。".into());
            cx.notify();
            return;
        }
        let mut next = self.settings.clone();
        next.wallpaper_source = "custom".into();
        next.wallpaper = None;
        next.auto_rotate = true;
        if let Err(error) = next.save() {
            self.onboarding.error = Some(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.rebuild_wallpaper_pool(None);
        self.idle_secs = 0;
        self.onboarding.error = None;
        cx.notify();
    }

    pub(crate) fn render_onboarding(
        &self,
        t: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        use crate::components::button;

        let _ = window;
        let state = &self.onboarding;
        let step = state.step;
        let locked = self.onboarding_locked();
        let title = match step {
            0 => "初始化启动台 · 后端 ww-manager",
            1 => "初始化启动台 · 游戏目录",
            2 => "安装引导",
            _ => "初始化启动台 · 壁纸与主题",
        };
        let subtitle = match step {
            2 => "逐步完成 Linux 运行环境检查与安装。所有内容都装在本机，不会改动游戏存档。",
            _ => {
                "按步骤准备 ww-manager 后端、游戏目录、Linux 运行环境和壁纸主题。所有内容都装在本机，不会改动游戏存档。"
            }
        };

        let body = match step {
            0 => self.render_onboarding_backend(t, cx),
            1 => self.render_onboarding_game_dir(t, cx),
            2 => self.render_onboarding_runtime(t, cx),
            _ => self.render_onboarding_wallpaper(t, cx),
        };

        let footnote = match step {
            0 => "先安装或连接 ww-manager 后端。",
            1 => {
                if state.branch == Some(OnboardingBranch::New) {
                    "选择下载目标目录后继续。"
                } else {
                    "确认游戏目录后继续。"
                }
            }
            2 => {
                if self.setup.as_ref().is_some_and(|setup| setup.prefix_ready) {
                    "Linux 运行环境已就绪。"
                } else {
                    "可以现在安装，也可以稍后在安装页中安装。"
                }
            }
            _ => "选择壁纸后进入启动台。",
        };

        let can_next = match step {
            0 => self.backend.is_some(),
            1 => state.branch.is_some() && self.onboarding_dir_candidate(cx).is_some(),
            2 => true,
            _ => true,
        };
        let next_label = match step {
            0 | 1 => "下一步",
            2 => {
                let ready = self
                    .setup
                    .as_ref()
                    .is_some_and(|setup| setup.proton_dir.is_some() && setup.prefix_ready);
                if ready {
                    "下一步"
                } else {
                    "稍后安装，下一步"
                }
            }
            _ => "进入启动台",
        };

        card(t)
            .w(px(740.))
            .bg(t.panel_strong)
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .relative()
                            .size(px(36.))
                            .rounded_full()
                            .bg(t.primary_container)
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(AppIcon::Orbit, 34., t.accent).absolute().inset_0())
                            .child(icon(AppIcon::Star, 19., t.gold)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(19.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(t.text)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .line_height(px(17.))
                                    .text_color(t.text_muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.))
                    .child(step_chip(t, 0, "后端 ww-manager", step == 0, step > 0))
                    .child(step_chip(t, 1, "游戏目录", step == 1, step > 1))
                    .child(step_chip(
                        t,
                        2,
                        "Linux 运行环境",
                        step == 2,
                        step > 2 || (step > 1 && state.branch == Some(OnboardingBranch::New)),
                    ))
                    .child(step_chip(t, 3, "壁纸与主题", step == 3, false)),
            )
            .child(hline(t))
            .child(
                div()
                    .id("onboarding-body")
                    .max_h(px(430.))
                    .overflow_y_scrollbar()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(body),
            )
            .when_some(state.error.clone(), |dialog, error| {
                dialog.child(inline_warning(t, error))
            })
            .child(hline(t))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(11.5))
                            .text_color(t.text_faint)
                            .child(footnote),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(small_button(
                                "onboarding-skip",
                                "稍后再说",
                                ButtonKind::Outline,
                                t,
                                locked,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.dismiss_onboarding(cx);
                                }),
                            ))
                            .when(step > 0, |row| {
                                row.child(small_button(
                                    "onboarding-back",
                                    "上一步",
                                    ButtonKind::Outline,
                                    t,
                                    locked,
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.onboarding_back(cx);
                                    }),
                                ))
                            })
                            .child(button(
                                "onboarding-next",
                                next_label,
                                ButtonKind::Filled,
                                t,
                                locked || !can_next,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.onboarding_next(cx);
                                }),
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_onboarding_backend(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let ready = self.backend.is_some();
        let installed = self.backend_install_running;
        let locked = self.onboarding_locked();
        let program = BackendConfig::default().program;
        let version = self
            .status
            .as_ref()
            .and_then(|status| status.tool_version.clone());
        let note = self.onboarding.note.clone();
        let backend_error = self.backend_error.clone();

        let mut section = div().flex().flex_col().gap(px(12.));
        if ready {
            let managed_copy = managed::is_managed(Path::new(&program));
            let mut summary = if let Some(version) = version {
                format!("已连接 ww-manager {version}")
            } else {
                "已找到 ww-manager".to_string()
            };
            if managed_copy {
                summary.push_str("，运行在启动器托管的数据目录。");
            } else {
                summary.push_str("（使用本机已有安装）。");
            }
            section = section.child(check_copy(t, summary)).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_faint)
                            .child("后端命令"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .font_family(crate::app::data_font())
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .text_ellipsis()
                            .child(program),
                    )
                    .child(small_button(
                        "onboarding-backend-reconnect",
                        "重新连接",
                        ButtonKind::Outline,
                        t,
                        locked,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.reconnect_backend(cx);
                        }),
                    )),
            );
        } else {
            section = section
                .child(paragraph(
                    t,
                    "尚未连接 ww-manager。启动器会下载官方 uv，再由它把 ww-manager 和 Python 3.13 装进启动器自己的数据目录，不影响系统里的其他工具。",
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .child(small_button(
                            "onboarding-backend-install",
                            if installed {
                                "正在安装 ww-manager…"
                            } else {
                                "一键安装 ww-manager"
                            },
                            ButtonKind::Filled,
                            t,
                            locked,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.start_backend_install(cx);
                            }),
                        ))
                        .when(installed, |row| {
                            row.child(small_button(
                                "onboarding-backend-cancel",
                                "取消安装",
                                ButtonKind::Outline,
                                t,
                                false,
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.cancel_backend_install(cx);
                                }),
                            ))
                        }),
                );
            if !note.is_empty() {
                section = section.child(
                    div()
                        .rounded(px(12.))
                        .bg(t.surface_dim)
                        .border_1()
                        .border_color(t.border_soft)
                        .px(px(12.))
                        .py(px(8.))
                        .text_size(px(11.))
                        .line_height(px(17.))
                        .text_color(if installed { t.accent } else { t.text_muted })
                        .child(note),
                );
            }
            if let Some(error) = backend_error {
                section = section.child(hint(t, format!("当前后端错误：{error}")));
            }
        }
        section.into_any_element()
    }

    fn render_onboarding_game_dir(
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
                    "选择一个已存在的空目录作为下载目标；进入启动台后再下载游戏。Linux 运行环境会在游戏本体就绪后安装。",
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

    fn render_onboarding_runtime(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let setup = self.setup.as_ref();
        let proton_ok = setup.is_some_and(|setup| setup.proton_dir.is_some());
        let prefix_ok = setup.is_some_and(|setup| setup.prefix_ready);
        let game_ok = setup.is_some_and(|setup| setup.game_exists);
        let exe_ok = setup.is_some_and(|setup| setup.game_exe_exists);
        let proton_path = setup
            .and_then(|setup| {
                setup
                    .proton_dir
                    .as_ref()
                    .map(|path| path.display().to_string())
            })
            .or_else(|| setup.and_then(|setup| setup.proton_version.clone()))
            .unwrap_or_else(|| "尚未安装 dwproton".into());
        let prefix_path = setup
            .map(|setup| setup.prefix_dir.display().to_string())
            .unwrap_or_else(|| "尚未配置 prefix".into());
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
            .unwrap_or_else(|| "正在安装 Linux 运行环境".into());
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
            .child(self.check_row(t, "dwproton 运行时", &proton_path, proton_ok, setup.is_some()))
            .child(self.check_row(t, "Wine prefix 与 DLL", &prefix_path, prefix_ok, setup.is_some()))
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
                    .child("一键安装"),
            )
            .child(paragraph(
                t,
                "由启动器下载并校验 dwproton，初始化 Wine prefix，配置 DXVK、VKD3D、字体与 NGX。不会自动调用 sudo 或系统包管理器。",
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
                            "正在安装…"
                        } else if ready {
                            "检查 / 修复运行环境"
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

    fn render_onboarding_wallpaper(
        &self,
        t: Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let pack = &self.wallpaper_pack;
        let installed = pack.installed_count;
        let total = pack.total_count;
        let complete = pack.complete;
        let busy = self.wallpaper_busy;
        let pick_busy = self.wallpaper_pick_busy;
        let locked = self.onboarding_locked();
        let custom_count = self.custom_images.len();
        let source_official = self.settings.wallpaper_source == "official";
        let source_custom = self.settings.wallpaper_source == "custom";
        let auto_rotate = self.settings.auto_rotate;
        let current_key = self.settings.wallpaper.clone();
        let custom_path = self.settings.custom_wallpaper_path.clone();
        let fetch_label = if busy {
            "正在拉取壁纸包…".to_string()
        } else if complete {
            "壁纸包已完整".to_string()
        } else if installed > 0 {
            format!("继续拉取（{installed}/{total}）")
        } else if total > 0 {
            format!("下载官方壁纸包 · {}", format_bytes(pack.total_bytes))
        } else {
            "下载官方壁纸包".to_string()
        };
        let fetch_disabled = locked || busy || pick_busy || total == 0 || complete;
        let progress_view = self
            .wallpaper_progress
            .as_ref()
            .map(|progress| ProgressView {
                kind: None,
                label: if progress.file.is_empty() {
                    format!(
                        "正在拉取壁纸包 {}/{} · 校验完成",
                        progress.index, progress.count
                    )
                } else {
                    format!(
                        "正在拉取壁纸包 {}/{} · {}",
                        progress.index, progress.count, progress.file
                    )
                },
                completed: progress.completed_bytes as f64,
                total: (progress.total_bytes > 0).then_some(progress.total_bytes as f64),
                speed: None,
                seq: 0,
                file: if progress.file.is_empty() {
                    None
                } else {
                    Some(progress.file.clone())
                },
                action: None,
                downloading: None,
            });

        let official: Vec<(String, String, PathBuf)> =
            match ops::installed_wallpaper_pack_items(&self.wallpaper_pack) {
                Some(items) => items
                    .into_iter()
                    .map(|item| {
                        (
                            format!("pack:{}", item.id),
                            item.title.clone(),
                            item.path.clone(),
                        )
                    })
                    .collect(),
                None => self
                    .builtin_wallpapers
                    .iter()
                    .map(|wallpaper| {
                        (
                            wallpaper.key.clone(),
                            wallpaper.title.clone(),
                            wallpaper.path.clone(),
                        )
                    })
                    .collect(),
            };
        let official_cards: Vec<_> = official
            .into_iter()
            .enumerate()
            .map(|(index, (key, title, path))| {
                let selected =
                    source_official && !auto_rotate && current_key.as_deref() == Some(key.as_str());
                let click_key = key.clone();
                div()
                    .id(("onboarding-wp-official", index))
                    .w(px(118.))
                    .rounded(px(14.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border_soft })
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .when(!locked, |card| {
                        card.cursor_pointer()
                            .hover(move |style| style.bg(t.row_hover))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_fixed_wallpaper(&click_key, cx);
                            }))
                    })
                    .when(locked, |card| card.opacity(0.6))
                    .child(
                        img(path)
                            .w_full()
                            .h(px(60.))
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(if selected {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
                            .text_color(if selected { t.accent } else { t.text_secondary })
                            .text_ellipsis()
                            .child(title),
                    )
            })
            .collect();

        let custom_cards: Vec<_> = self
            .custom_images
            .clone()
            .into_iter()
            .enumerate()
            .map(|(index, image)| {
                let key = format!("custom:{}", image.path.display());
                let selected =
                    source_custom && !auto_rotate && current_key.as_deref() == Some(key.as_str());
                let path = image.path.clone();
                div()
                    .id(("onboarding-wp-custom", index))
                    .w(px(118.))
                    .rounded(px(14.))
                    .bg(t.surface_dim)
                    .border_1()
                    .border_color(if selected { t.accent } else { t.border_soft })
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .when(!locked, |card| {
                        card.cursor_pointer()
                            .hover(move |style| style.bg(t.row_hover))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.set_custom_fixed_wallpaper(&path, cx);
                            }))
                    })
                    .when(locked, |card| card.opacity(0.6))
                    .child(
                        img(image.path)
                            .w_full()
                            .h(px(60.))
                            .rounded(px(9.))
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(if selected { t.accent } else { t.text_secondary })
                            .text_ellipsis()
                            .child(image.name),
                    )
            })
            .collect();

        let custom_summary = if let Some(path) = custom_path {
            if custom_count > 0 {
                format!("已选择 {custom_count} 张本地图片：{path}")
            } else {
                format!("自定义路径：{path}")
            }
        } else {
            "还没有自定义背景；只读取所选目录第一层的图片，不改动原文件。".to_string()
        };

        let mut section = div()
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
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.text)
                            .child("官方壁纸包"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(t.text_muted)
                            .child(if total > 0 {
                                format!("{installed} / {total} 张")
                            } else {
                                "读取中…".to_string()
                            }),
                    ),
            )
            .child(paragraph(
                t,
                "选择官方壁纸、下载官方壁纸包，或使用本地图片作为启动台背景；之后可在「壁纸与背景设置」中继续调整轮播。",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-fetch",
                        fetch_label,
                        ButtonKind::Filled,
                        t,
                        fetch_disabled,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_wallpaper_fetch(cx);
                        }),
                    ))
                    .when(busy, |row| {
                        row.child(small_button(
                            "onboarding-wp-cancel",
                            "取消下载",
                            ButtonKind::Outline,
                            t,
                            false,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.request_cancel(cx);
                            }),
                        ))
                    }),
            );
        if let Some(progress) = progress_view.as_ref() {
            section = section
                .child(progress_bar(
                    t,
                    Some(progress),
                    self.wave_phase,
                    self.progress_style(),
                    self.wave_motion_allowed(),
                    true,
                    true,
                ))
                .child(hint(t, progress.label.clone()));
        }
        section = section
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(official_cards),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-default-rotation",
                        "保持默认轮播",
                        if source_official && auto_rotate {
                            ButtonKind::Filled
                        } else {
                            ButtonKind::Outline
                        },
                        t,
                        locked,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.onboarding_default_rotation(cx);
                        }),
                    )),
            )
            .child(hline(t))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("自定义壁纸"),
            )
            .child(hint(t, custom_summary))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(small_button(
                        "onboarding-wp-pick-dir",
                        "选择本地目录…",
                        ButtonKind::Outline,
                        t,
                        locked || busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_wallpaper_picker("directory", cx);
                        }),
                    ))
                    .child(small_button(
                        "onboarding-wp-pick-file",
                        "选择单张图片…",
                        ButtonKind::Outline,
                        t,
                        locked || busy,
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_wallpaper_picker("file", cx);
                        }),
                    ))
                    .when(custom_count > 0, |row| {
                        row.child(small_button(
                            "onboarding-wp-custom-rotation",
                            "使用自定义轮播",
                            if source_custom && auto_rotate {
                                ButtonKind::Filled
                            } else {
                                ButtonKind::Outline
                            },
                            t,
                            locked || busy,
                            cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.onboarding_custom_rotation(cx);
                            }),
                        ))
                    }),
            );
        if custom_count > 0 {
            section = section.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(8.))
                    .children(custom_cards),
            );
        }
        let custom_theme = self.settings.theme_mode == "custom";
        let current_theme_rgb =
            parse_hex_color(&self.settings.theme_color).unwrap_or([0x7F, 0xE0, 0xE6]);
        let current_theme_hex = self.settings.theme_color.clone();
        let theme_presets: [([u8; 3], &str); 8] = [
            ([0x7F, 0xE0, 0xE6], "#7FE0E6"),
            ([0x8E, 0xD2, 0xFF], "#8ED2FF"),
            ([0x9D, 0xB7, 0xFF], "#9DB7FF"),
            ([0xC6, 0xA7, 0xFF], "#C6A7FF"),
            ([0xFF, 0x9E, 0xC4], "#FF9EC4"),
            ([0xFF, 0xB8, 0x6B], "#FFB86B"),
            ([0x9D, 0xDF, 0xA0], "#9DDFA0"),
            ([0xF2, 0xD3, 0x6B], "#F2D36B"),
        ];
        let theme_presets: Vec<_> = theme_presets
            .into_iter()
            .enumerate()
            .map(|(index, (rgb, _hex))| {
                let selected = custom_theme && current_theme_rgb == rgb;
                div()
                    .id(("onboarding-theme-preset", index))
                    .size(px(30.))
                    .rounded_full()
                    .bg(rgb_hsla(rgb))
                    .border_2()
                    .border_color(if selected { t.text } else { t.border })
                    .when(!locked, |swatch| {
                        swatch
                            .cursor_pointer()
                            .hover(move |style| style.opacity(0.86))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.apply_theme_color(rgb, cx);
                            }))
                    })
                    .when(locked, |swatch| swatch.opacity(0.6))
            })
            .collect();
        section = section
            .child(hline(t))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text)
                    .child("主题色"),
            )
            .child(paragraph(
                t,
                "默认跟随当前壁纸取色，也可以选择预设主题色覆盖整组配色；之后可在「设置 · 外观」中继续调整。",
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(segmented_option(
                        "onboarding-theme-wallpaper",
                        "跟随壁纸",
                        !custom_theme,
                        t,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if locked {
                                return;
                            }
                            this.settings.theme_mode = "wallpaper".into();
                            match this.settings.save() {
                                Ok(()) => this.notify_ok("主题色将跟随壁纸"),
                                Err(error) => this.notify_error(error),
                            }
                            cx.notify();
                        }),
                    ))
                    .child(segmented_option(
                        "onboarding-theme-custom",
                        "自定义",
                        custom_theme,
                        t,
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            if locked {
                                return;
                            }
                            this.settings.theme_mode = "custom".into();
                            match this.settings.save() {
                                Ok(()) => this.notify_ok("已切换到自定义主题色"),
                                Err(error) => this.notify_error(error),
                            }
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .children(theme_presets),
            )
            .child(hint(
                t,
                format!(
                    "当前主题色：{}（{}）",
                    current_theme_hex,
                    if custom_theme { "自定义" } else { "跟随壁纸" }
                ),
            ));
        section.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ww_manager_default_path() {
        let path =
            parse_ww_manager_default_path(r#"{"default_path": "/home/user/Games/WutheringWaves"}"#);
        assert_eq!(path, Some(PathBuf::from("/home/user/Games/WutheringWaves")));
        assert_eq!(
            parse_ww_manager_default_path(r#"{"default_path": ""}"#),
            None
        );
        assert_eq!(parse_ww_manager_default_path("not json"), None);
    }

    #[test]
    fn default_game_dir_aligns_with_ww_manager_convention() {
        assert_eq!(
            default_game_dir_path(Path::new("/home/user")),
            PathBuf::from("/home/user/Games/WutheringWaves")
        );
    }
}
