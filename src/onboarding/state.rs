use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::thread;

use gpui_kit::prelude::*;
use ww_launcher::managed;

use gpui_kit::Window;

use crate::app::{LauncherView, Modal, Page, UiMessage};
use super::paths::{
    default_game_dir_path, home_dir, resolved_game_dir, ww_manager_recorded_game_dir,
};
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

impl LauncherView {
    pub fn onboarding_locked(&self) -> bool {
        self.backend_install_running
            || self.onboarding_pick_busy
            || self.wallpaper_busy
            || self.wallpaper_pick_busy
            || self.setup_running
            || self.tool_updating
    }

    pub(super) fn onboarding_default_game_dir(&self) -> Option<PathBuf> {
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

    pub(super) fn onboarding_dir_candidate(&self, cx: &Context<Self>) -> Option<PathBuf> {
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
}
