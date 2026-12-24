use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::component::input::InputState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Hsla, Window, rgba};
use serde_json::Value;
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};

use crate::model::{
    AppSettings, CleanCategory, ConfigSnapshot, LogLookup, RealStatus, ResourceTier, SetupStatus,
    friendly_error,
};
use crate::theme::{Palette, extract_palette};

pub const SANS: &str = "Noto Sans CJK SC";
pub const DATA_FONT: &str = "JetBrainsMono NF";
const BACKEND_POLL_INTERVAL: Duration = Duration::from_millis(80);
const WAVE_INTERVAL: Duration = Duration::from_millis(40);
const TOAST_DURATION: Duration = Duration::from_millis(3200);
pub const TIER_LABELS: [(&str, &str, &str); 3] = [
    ("SD", "标清", "流畅"),
    ("HD", "高清", "均衡"),
    ("UHD", "极致", "精细"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Install,
    Clean,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    App,
    Config,
}

#[derive(Clone)]
pub struct Wallpaper {
    pub key: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub path: PathBuf,
    pub palette: Palette,
}

#[derive(Clone)]
pub struct Server {
    pub key: &'static str,
    pub name: &'static str,
    pub version: String,
    pub color: Hsla,
}

#[derive(Clone)]
pub struct ProgressView {
    pub label: String,
    pub completed: f64,
    pub total: Option<f64>,
}

#[derive(Clone)]
pub struct Toast {
    pub message: String,
    pub kind: ToastKind,
    pub expires: Instant,
}

#[derive(Clone, Copy)]
pub enum ToastKind {
    Success,
    Error,
}

#[derive(Clone)]
pub enum ConfirmAction {
    SetupRun,
    CleanTargets(Vec<(String, Option<String>)>),
    RemoveTier(String),
    InstallTier(String),
    Checkout(String),
    DownloadGame { server: String, tier: String },
    Incremental(String),
    UpdateTool,
}

#[derive(Clone)]
pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

pub enum Modal {
    None,
    Confirm(ConfirmDialog),
    EditConfig { key: String, description: String },
    EditGameDir,
    Log(LogLookup),
}

pub enum UiMessage {
    Status(Result<Value, BackendError>),
    Config(Result<Value, BackendError>),
    Resources(Result<Value, BackendError>),
    SetupCheck(Result<Value, BackendError>),
    Clean(Result<Value, BackendError>),
    CleanDone(Result<Value, BackendError>),
    SetupDone(Result<Value, BackendError>),
    Launch(Result<Value, BackendError>),
    Log(Result<Value, BackendError>),
    ConfigSet(Result<Value, BackendError>),
    ConfigReset(Result<Value, BackendError>),
    TierAction {
        tier: String,
        result: Result<Value, BackendError>,
    },
    Checkout(Result<Value, BackendError>),
    GameJob {
        label: String,
        result: Result<Value, BackendError>,
    },
    Incremental {
        action: String,
        result: Result<Value, BackendError>,
    },
    ToolUpdate(Result<Value, BackendError>),
}

pub struct LauncherView {
    pub wallpapers: Vec<Wallpaper>,
    pub order: Vec<usize>,
    pub order_pos: usize,
    pub current: usize,
    pub paused: bool,
    pub idle_secs: u64,
    pub servers: Vec<Server>,
    pub selected_server: usize,
    pub download_server: usize,
    pub download_tier: usize,
    pub tier_index: usize,
    pub tier_open: bool,
    pub page: Page,
    pub settings_tab: SettingsTab,
    pub settings: AppSettings,
    pub settings_dirty: bool,
    pub backend: Option<BackendClient>,
    pub backend_error: Option<String>,
    pub status: Option<RealStatus>,
    pub config: Option<ConfigSnapshot>,
    pub resources: Option<Vec<ResourceTier>>,
    pub setup: Option<SetupStatus>,
    pub clean_categories: Option<Vec<CleanCategory>>,
    pub selected_clean: Vec<String>,
    pub log_lookup: Option<LogLookup>,
    pub status_busy: bool,
    pub config_busy: bool,
    pub resources_busy: bool,
    pub setup_busy: bool,
    pub clean_busy: bool,
    pub log_busy: bool,
    pub config_mutating: bool,
    pub setup_running: bool,
    pub launching: bool,
    pub checkout_busy: bool,
    pub game_job: Option<String>,
    pub incremental_busy: Option<String>,
    pub tool_updating: bool,
    pub tier_busy: Option<String>,
    pub modal: Modal,
    pub text_input: Entity<InputState>,
    pub ui_tx: Sender<UiMessage>,
    pub last_log: Option<String>,
    pub progress: Option<ProgressView>,
    pub wave_phase: f32,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
}

impl LauncherView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let specs = [
            ("night", "夜潮", "原创默认 · 月升", "wallpapers/night.png"),
            ("jade", "翠潮", "原创默认 · 汐林", "wallpapers/jade.png"),
            ("amber", "余晖", "原创默认 · 熔金", "wallpapers/amber.png"),
        ];
        let wallpapers: Vec<Wallpaper> = specs
            .iter()
            .map(|(key, title, subtitle, rel)| {
                let path = asset(rel);
                let palette = extract_palette(&path);
                Wallpaper {
                    key,
                    title,
                    subtitle,
                    path,
                    palette,
                }
            })
            .collect();
        let settings = AppSettings::load();
        let current = settings
            .wallpaper
            .as_deref()
            .and_then(|key| wallpapers.iter().position(|w| w.key == key))
            .unwrap_or(0);
        let page = if settings.start_page == "install" {
            Page::Install
        } else {
            Page::Home
        };
        let initial_server = 0;
        let (ui_tx, ui_rx) = mpsc::channel();
        let (backend, backend_error) = match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => (Some(client), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let status_busy = false;
        let text_input = cx.new(|cx| InputState::new(window, cx));
        let settings_tab = SettingsTab::App;

        let mut view = Self {
            wallpapers,
            order: (0..specs.len()).collect(),
            order_pos: 0,
            current,
            paused: false,
            idle_secs: 0,
            servers: crate::model::SERVERS
                .iter()
                .map(|server| Server {
                    key: server.key,
                    name: server.name,
                    version: "—".into(),
                    color: Hsla::from(rgba(server.color)),
                })
                .collect(),
            selected_server: initial_server,
            download_server: initial_server,
            download_tier: 1,
            tier_index: 0,
            tier_open: false,
            page,
            settings_tab,
            settings,
            settings_dirty: false,
            backend,
            backend_error,
            status: None,
            config: None,
            resources: None,
            setup: None,
            clean_categories: None,
            selected_clean: Vec::new(),
            log_lookup: None,
            status_busy,
            config_busy: false,
            resources_busy: false,
            setup_busy: false,
            clean_busy: false,
            log_busy: false,
            config_mutating: false,
            setup_running: false,
            launching: false,
            checkout_busy: false,
            game_job: None,
            incremental_busy: None,
            tool_updating: false,
            tier_busy: None,
            modal: Modal::None,
            text_input,
            ui_tx,
            last_log: None,
            progress: None,
            wave_phase: 0.0,
            toast: None,
            toast_seq: 0,
        };

        if view.backend.is_some() {
            view.refresh_status(cx);
            view.refresh_config(cx);
            view.refresh_setup(cx);
            if page == Page::Install {
                view.refresh_resources(cx);
            }
            if page == Page::Clean && view.effective_path().is_some() {
                view.refresh_clean(cx);
            }
        }

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BACKEND_POLL_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    let mut dirty = false;
                    for message in ui_rx.try_iter() {
                        this.apply_ui_message(message, cx);
                        dirty = true;
                    }
                    if let Some(backend) = &this.backend {
                        for event in backend.drain_events() {
                            this.apply_backend_event(event);
                            dirty = true;
                        }
                    }
                    if let Some(toast) = &this.toast
                        && Instant::now() >= toast.expires
                    {
                        this.toast = None;
                        dirty = true;
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let keep_going = this.update(cx, |this, cx| {
                    let mut dirty = false;
                    if this.settings.auto_rotate && !this.paused && this.modal_is_none() {
                        this.idle_secs += 1;
                        if this.idle_secs >= this.settings.rotate_secs.clamp(5, 300) {
                            this.step_wallpaper(1);
                            this.idle_secs = 0;
                            dirty = true;
                        }
                    } else {
                        this.idle_secs = 0;
                    }
                    if dirty {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WAVE_INTERVAL).await;
                let keep_going = this.update(cx, |this, cx| {
                    if this.wave_active() {
                        this.wave_phase = (this.wave_phase + 0.022) % 1.0;
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    pub fn palette(&self) -> Palette {
        self.wallpapers[self.current].palette
    }

    pub fn modal_is_none(&self) -> bool {
        matches!(self.modal, Modal::None)
    }

    pub fn wave_active(&self) -> bool {
        self.wave_motion_allowed() && (self.progress.is_some() || self.setup_running)
    }

    pub fn wave_motion_allowed(&self) -> bool {
        self.settings.wave_motion && !self.settings.reduce_motion
    }

    pub fn step_wallpaper(&mut self, step: isize) {
        let len = self.order.len() as isize;
        if len == 0 {
            return;
        }
        let previous = self.current;
        self.order_pos = (self.order_pos as isize + step).rem_euclid(len) as usize;
        if self.order_pos == 0 {
            shuffle(&mut self.order);
            if self.order.len() > 1 && self.order[0] == previous {
                self.order.swap(0, 1);
            }
        }
        self.current = self.order[self.order_pos];
        self.settings.wallpaper = Some(self.wallpapers[self.current].key.to_string());
        self.idle_secs = 0;
        let _ = self.settings.save();
    }

    pub fn select_wallpaper(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.wallpapers.len() {
            self.current = index;
            self.settings.wallpaper = Some(self.wallpapers[index].key.to_string());
            self.idle_secs = 0;
            let _ = self.settings.save();
            cx.notify();
        }
    }

    pub fn set_toast(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast_seq += 1;
        self.toast = Some(Toast {
            message: message.into(),
            kind,
            expires: Instant::now() + TOAST_DURATION,
        });
    }

    pub fn notify_ok(&mut self, message: impl Into<String>) {
        self.set_toast(message, ToastKind::Success);
    }

    pub fn notify_error(&mut self, message: impl Into<String>) {
        self.set_toast(message, ToastKind::Error);
    }

    pub fn notify_error_from(&mut self, error: &BackendError) {
        let message = friendly_error(error);
        self.notify_error(message);
    }

    pub fn effective_path(&self) -> Option<PathBuf> {
        crate::model::game_path_from(&self.settings, self.config.as_ref())
    }

    pub fn path_required(&mut self) -> Option<PathBuf> {
        let path = self.effective_path();
        if path.is_none() {
            self.notify_error("请先在设置或安装引导中选择游戏目录");
        }
        path
    }

    pub fn open_modal(&mut self, modal: Modal, cx: &mut Context<Self>) {
        self.modal = modal;
        self.tier_open = false;
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.tier_open = false;
        match page {
            Page::Home => self.refresh_status(cx),
            Page::Install => {
                self.refresh_setup(cx);
                self.refresh_resources(cx);
            }
            Page::Clean => self.refresh_clean(cx),
            Page::Settings => self.refresh_config(cx),
        }
        cx.notify();
    }

    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            self.status_busy = false;
            cx.notify();
            return;
        };
        if self.status_busy {
            return;
        }
        self.status_busy = true;
        spawn_status(client, self.ui_tx.clone(), self.effective_path());
        cx.notify();
    }

    pub fn refresh_config(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.config_busy {
            return;
        }
        self.config_busy = true;
        spawn_config(client, self.ui_tx.clone());
        cx.notify();
    }

    pub fn refresh_resources(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.effective_path() else {
            self.resources = None;
            return;
        };
        if self.resources_busy {
            return;
        }
        self.resources_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.resource_list(&path);
            let _ = tx.send(UiMessage::Resources(result));
        });
        cx.notify();
    }

    pub fn refresh_setup(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.setup_busy {
            return;
        }
        self.setup_busy = true;
        let tx = self.ui_tx.clone();
        let path = self.effective_path();
        thread::spawn(move || {
            let result = client.setup_check(path.as_deref());
            let _ = tx.send(UiMessage::SetupCheck(result));
        });
        cx.notify();
    }

    pub fn refresh_clean(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.path_required() else {
            self.clean_categories = None;
            cx.notify();
            return;
        };
        if self.clean_busy {
            return;
        }
        self.clean_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.clean_list(&path);
            let _ = tx.send(UiMessage::Clean(result));
        });
        cx.notify();
    }

    pub fn request_log(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.log_busy {
            return;
        }
        self.log_busy = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.log(&path);
            let _ = tx.send(UiMessage::Log(result));
        });
        cx.notify();
    }

    pub fn select_server(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.servers.len() {
            return;
        }
        self.selected_server = index;
        self.idle_secs = 0;
        if let Some(status) = &self.status {
            let active = status.server.as_deref();
            let target = self.servers[index].key;
            if active != Some(target) {
                self.open_modal(
                    Modal::Confirm(ConfirmDialog {
                        title: "切换服务器".into(),
                        message: format!(
                            "将尝试把游戏切换到{}。可能需要下载差分资源，请确认已了解 ww-manager 的提示。",
                            self.servers[index].name
                        ),
                        confirm_label: "开始切换".into(),
                        danger: true,
                        action: ConfirmAction::Checkout(target.to_string()),
                    }),
                    cx,
                );
            }
        }
        cx.notify();
    }

    pub fn select_tier_preview(&mut self, index: usize, cx: &mut Context<Self>) {
        self.tier_index = index;
        self.tier_open = false;
        cx.notify();
    }

    pub fn launch_game(&mut self, cx: &mut Context<Self>) {
        if self.launching {
            return;
        }
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        self.launching = true;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.launch(&path);
            let _ = tx.send(UiMessage::Launch(result));
        });
        cx.notify();
    }

    pub fn start_setup(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.setup_running {
            return;
        }
        self.setup_running = true;
        self.modal = Modal::None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.setup_run(&path, true, false, false, false, None);
            let _ = tx.send(UiMessage::SetupDone(result));
        });
        cx.notify();
    }

    pub fn ask_install_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        let upper = tier.to_uppercase();
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: format!("安装 {upper} 画质包"),
                message: format!(
                    "将调用 ww-manager 下载并校验 {upper} 画质资源，可能需要数十 GB 磁盘空间和较长时间。安装过程中可查看底部实时进度。"
                ),
                confirm_label: "开始下载".into(),
                danger: false,
                action: ConfirmAction::InstallTier(upper),
            }),
            cx,
        );
    }

    pub fn install_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        if self.tier_busy.is_some() {
            return;
        }
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        let resource = self
            .resources
            .as_ref()
            .and_then(|rows| rows.iter().find(|row| row.tier.eq_ignore_ascii_case(tier)));
        let state = resource.map(|row| row.state.as_str()).unwrap_or("missing");
        let force = false;
        let force_md5 = state == "unverified";
        let tier_owned = tier.to_string();
        self.tier_busy = Some(tier_owned.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.resource_install(&path, &tier_owned, None, force_md5, force);
            let _ = tx.send(UiMessage::TierAction {
                tier: tier_owned,
                result,
            });
        });
        cx.notify();
    }

    pub fn use_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        if self.tier_busy.is_some() {
            return;
        }
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        let tier_owned = tier.to_string();
        self.tier_busy = Some(tier_owned.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.resource_use(&path, &tier_owned);
            let _ = tx.send(UiMessage::TierAction {
                tier: tier_owned,
                result,
            });
        });
        cx.notify();
    }

    pub fn ask_remove_tier(&mut self, tier: &str, cx: &mut Context<Self>) {
        let upper = tier.to_uppercase();
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: format!("移除 {upper} 画质包"),
                message: "将删除该画质档位的已安装文件，之后可以重新安装。".into(),
                confirm_label: "移除".into(),
                danger: true,
                action: ConfirmAction::RemoveTier(upper),
            }),
            cx,
        );
    }

    pub fn ask_setup_run(&mut self, cx: &mut Context<Self>) {
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "安装 Linux 运行环境".into(),
                message: "将调用 ww-manager 的 setup_linux 脚本，可能安装 Wine/Proton 等依赖并修改用户目录下的环境。脚本输出会显示在底部状态栏。".into(),
                confirm_label: "开始安装".into(),
                danger: true,
                action: ConfirmAction::SetupRun,
            }),
            cx,
        );
    }

    pub fn ask_clean_selected(&mut self, cx: &mut Context<Self>) {
        let Some(categories) = &self.clean_categories else {
            return;
        };
        let mut targets = Vec::new();
        let mut has_uninstall = false;
        let mut has_tier_cleanup = false;
        let mut has_server_cleanup = false;
        for category in categories {
            for target in &category.targets {
                if self.selected_clean.contains(&target.key)
                    && !target.empty
                    && target.blocked.is_none()
                {
                    if target.cleanup == "uninstall" {
                        has_uninstall = true;
                    }
                    if target.cleanup == "tier" {
                        has_tier_cleanup = true;
                    }
                    if target.cleanup == "delta" {
                        has_server_cleanup = true;
                    }
                    targets.push((target.key.clone(), target.server.clone()));
                }
            }
        }
        if targets.is_empty() {
            self.notify_error("请先选择可清理的项目");
            cx.notify();
            return;
        }
        let message = if has_uninstall {
            "警告：选中的项目包含「卸载游戏本体」，将删除游戏目录下除 .ww_manager 以外的全部游戏文件，无法从启动器恢复。请确认仍要继续。".to_string()
        } else if has_tier_cleanup {
            "选中的项目包含画质档位资源，将移除对应档位的已安装文件与缓存，之后需要重新下载安装。此操作不可从启动器恢复。".to_string()
        } else if has_server_cleanup {
            "将删除选中服务器对应的缓存与切换补丁，之后可能需要重新下载。此操作不可从启动器恢复。"
                .to_string()
        } else {
            "将永久删除选中的缓存和残留文件，无法从启动器恢复。".to_string()
        };
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: if has_uninstall {
                    "确认卸载游戏本体？".into()
                } else {
                    format!("清理 {} 个项目", targets.len())
                },
                message,
                confirm_label: if has_uninstall {
                    "确认卸载".into()
                } else {
                    "确认清理".into()
                },
                danger: true,
                action: ConfirmAction::CleanTargets(targets),
            }),
            cx,
        );
    }

    pub fn open_game_dir(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.effective_path() else {
            self.notify_error("尚未设置游戏目录");
            cx.notify();
            return;
        };
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(&path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开游戏目录：{error}"));
        }
        cx.notify();
    }

    pub fn open_config_dir(&mut self, cx: &mut Context<Self>) {
        let path = crate::model::settings_path();
        let Some(parent) = path.parent() else {
            self.notify_error("配置路径无效");
            cx.notify();
            return;
        };
        if let Err(error) = std::fs::create_dir_all(parent) {
            self.notify_error(format!("无法创建配置目录：{error}"));
            cx.notify();
            return;
        }
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg(parent)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开配置目录：{error}"));
        }
        cx.notify();
    }

    pub fn reset_app_settings(&mut self, cx: &mut Context<Self>) {
        let game_dir = self.settings.game_dir.clone();
        self.settings = AppSettings::default();
        self.settings.game_dir = game_dir;
        self.current = 0;
        self.order = (0..self.wallpapers.len()).collect();
        self.order_pos = 0;
        self.idle_secs = 0;
        self.paused = false;
        match self.settings.save() {
            Ok(()) => self.notify_ok("已恢复默认应用设置"),
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn open_config_editor(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(config) = &self.config else {
            return;
        };
        let Some(item) = config.items.iter().find(|item| item.key == key) else {
            return;
        };
        let value = crate::model::edit_value(&item.value);
        let description = item.description.clone();
        let key = key.to_string();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditConfig { key, description }, cx);
    }

    pub fn open_game_dir_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .effective_path()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditGameDir, cx);
    }

    pub fn save_game_dir(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let value = self.text_input.read(cx).value().trim().to_string();
        self.settings.game_dir = value;
        self.settings_dirty = false;
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok("已保存游戏目录");
                self.modal = Modal::None;
                self.resources = None;
                self.clean_categories = None;
                self.selected_clean.clear();
                self.refresh_status(cx);
                self.refresh_setup(cx);
                if self.effective_path().is_some() {
                    self.refresh_resources(cx);
                }
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn save_config_edit(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let raw = self.text_input.read(cx).value().trim().to_string();
        let value = serde_json::from_str::<Value>(&raw).unwrap_or(Value::String(raw));
        if self.config_mutating {
            return;
        }
        self.config_mutating = true;
        self.modal = Modal::None;
        let tx = self.ui_tx.clone();
        let key = key.to_string();
        thread::spawn(move || {
            let result = client.config_set(&key, value);
            let _ = tx.send(UiMessage::ConfigSet(result));
        });
        cx.notify();
    }

    pub fn reset_config_key(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.config_mutating {
            return;
        }
        self.config_mutating = true;
        let tx = self.ui_tx.clone();
        let key = key.to_string();
        thread::spawn(move || {
            let result = client.config_unset(&key);
            let _ = tx.send(UiMessage::ConfigReset(result));
        });
        cx.notify();
    }

    pub fn ask_download_game(&mut self, cx: &mut Context<Self>) {
        let server = self
            .servers
            .get(self.download_server)
            .map(|server| server.key.to_string())
            .unwrap_or_else(|| "cn".into());
        let server_name = self
            .servers
            .get(self.download_server)
            .map(|server| server.name)
            .unwrap_or("官服");
        let tier = TIER_LABELS
            .get(self.download_tier)
            .map(|(key, _, _)| (*key).to_string())
            .unwrap_or_else(|| "HD".into());
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "下载并安装游戏".into(),
                message: format!(
                    "将通过 ww-manager 下载 {server_name} 的 {tier} 游戏本体与资源包，可能需要数十 GB 磁盘空间和较长时间。已有文件会按清单补齐或校验。"
                ),
                confirm_label: "开始下载".into(),
                danger: false,
                action: ConfirmAction::DownloadGame { server, tier },
            }),
            cx,
        );
    }

    pub fn start_sync(&mut self, new_version: bool, recheck: bool, cx: &mut Context<Self>) {
        let label = if new_version {
            "正在校验新版本文件"
        } else if recheck {
            "正在重新哈希校验全部文件"
        } else {
            "正在校验并修复游戏文件"
        };
        self.start_game_job(
            label.to_string(),
            move |client, path| client.sync(&path, false, new_version, recheck),
            cx,
        );
    }

    fn start_game_job(
        &mut self,
        label: String,
        job: impl FnOnce(BackendClient, PathBuf) -> Result<Value, BackendError> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.game_job.is_some() {
            return;
        }
        self.game_job = Some(label.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = job(client, path);
            let _ = tx.send(UiMessage::GameJob { label, result });
        });
        cx.notify();
    }

    pub fn ask_incremental(&mut self, action: &str, cx: &mut Context<Self>) {
        let (title, message, confirm_label, danger) = if action == "apply" {
            (
                "应用增量更新",
                "将把已预下载的增量补丁应用到游戏目录，过程中可能替换大量文件。请确认当前没有运行游戏，并已了解 ww-manager 的提示。",
                "确认应用",
                true,
            )
        } else {
            (
                "预下载更新包",
                "将检查并预下载下一次版本更新所需的增量补丁，可能需要数 GB 磁盘空间和较长时间。",
                "开始预下载",
                false,
            )
        };
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: title.into(),
                message: message.into(),
                confirm_label: confirm_label.into(),
                danger,
                action: ConfirmAction::Incremental(action.to_string()),
            }),
            cx,
        );
    }

    pub fn ask_update_tool(&mut self, cx: &mut Context<Self>) {
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "更新 ww-manager".into(),
                message: "将调用 ww-manager 自带更新逻辑（源码仓库、AUR 或 uv 工具）。更新期间请保持网络连接，完成后启动器会自动重连后端。".into(),
                confirm_label: "开始更新".into(),
                danger: false,
                action: ConfirmAction::UpdateTool,
            }),
            cx,
        );
    }

    pub fn reconnect_backend(&mut self, cx: &mut Context<Self>) {
        self.backend = None;
        self.status = None;
        self.config = None;
        self.resources = None;
        self.setup = None;
        self.clean_categories = None;
        self.selected_clean.clear();
        self.progress = None;
        self.backend_error = None;
        match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => {
                self.backend = Some(client);
                self.notify_ok("ww-manager 已重新连接");
                self.refresh_status(cx);
                self.refresh_config(cx);
                self.refresh_setup(cx);
                match self.page {
                    Page::Install => {
                        self.refresh_resources(cx);
                    }
                    Page::Clean if self.effective_path().is_some() => self.refresh_clean(cx),
                    _ => {}
                }
            }
            Err(error) => {
                self.backend_error = Some(error.to_string());
                self.notify_error(format!("重新连接 ww-manager 失败：{error}"));
            }
        }
        cx.notify();
    }

    pub fn confirm_action(&mut self, action: ConfirmAction, cx: &mut Context<Self>) {
        match action {
            ConfirmAction::SetupRun => self.start_setup(cx),
            ConfirmAction::CleanTargets(targets) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.effective_path() else {
                    self.notify_error("请先在设置或安装引导中选择游戏目录");
                    cx.notify();
                    return;
                };
                if self.clean_busy {
                    return;
                }
                self.clean_busy = true;
                self.modal = Modal::None;
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let mut deleted = 0usize;
                    for (key, server) in targets {
                        match client.clean_delete(&path, &key, true, server.as_deref()) {
                            Ok(_) => deleted += 1,
                            Err(error) => {
                                let _ = tx.send(UiMessage::CleanDone(Err(error)));
                                return;
                            }
                        }
                    }
                    let _ = tx.send(UiMessage::CleanDone(Ok(serde_json::json!({
                        "deleted": deleted
                    }))));
                });
                cx.notify();
            }
            ConfirmAction::RemoveTier(tier) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.path_required() else {
                    cx.notify();
                    return;
                };
                if self.tier_busy.is_some() {
                    return;
                }
                self.modal = Modal::None;
                self.tier_busy = Some(tier.clone());
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.resource_remove(&path, &tier, true);
                    let _ = tx.send(UiMessage::TierAction { tier, result });
                });
                cx.notify();
            }
            ConfirmAction::InstallTier(tier) => {
                self.modal = Modal::None;
                self.install_tier(&tier, cx);
            }
            ConfirmAction::Checkout(server) => {
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.path_required() else {
                    cx.notify();
                    return;
                };
                if self.checkout_busy {
                    return;
                }
                self.modal = Modal::None;
                self.checkout_busy = true;
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.checkout(&path, &server, false, false, None);
                    let _ = tx.send(UiMessage::Checkout(result));
                });
                cx.notify();
            }
            ConfirmAction::DownloadGame { server, tier } => {
                self.modal = Modal::None;
                self.start_game_job(
                    format!("正在下载 {server} · {tier} 游戏文件"),
                    move |client, path| client.download(&path, &server, &tier, false),
                    cx,
                );
            }
            ConfirmAction::Incremental(action) => {
                self.modal = Modal::None;
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                let Some(path) = self.path_required() else {
                    cx.notify();
                    return;
                };
                if self.incremental_busy.is_some() {
                    return;
                }
                self.incremental_busy = Some(action.clone());
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.incremental(&path, &action, false, None, action == "apply");
                    let _ = tx.send(UiMessage::Incremental { action, result });
                });
                cx.notify();
            }
            ConfirmAction::UpdateTool => {
                self.modal = Modal::None;
                let Some(client) = self.backend.clone() else {
                    self.notify_error("ww-manager 后端未连接");
                    cx.notify();
                    return;
                };
                if self.tool_updating {
                    return;
                }
                self.tool_updating = true;
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = client.update();
                    let _ = tx.send(UiMessage::ToolUpdate(result));
                });
                cx.notify();
            }
        }
    }

    pub fn apply_ui_message(&mut self, message: UiMessage, cx: &mut Context<Self>) {
        match message {
            UiMessage::Status(result) => {
                self.status_busy = false;
                match result {
                    Ok(value) => match RealStatus::from_value(&value) {
                        Ok(status) => {
                            if let Some(key) = status.server.as_deref()
                                && let Some(index) =
                                    self.servers.iter().position(|server| server.key == key)
                            {
                                self.selected_server = index;
                                self.servers[index].version =
                                    status.game_version.clone().unwrap_or_else(|| "—".into());
                            }
                            if let Some(active) = &status.active_tier
                                && let Some(index) = crate::model::tier_index(active)
                            {
                                self.tier_index = index;
                            }
                            self.backend_error = None;
                            self.status = Some(status);
                            if self.resources.is_none() && self.effective_path().is_some() {
                                self.refresh_resources(cx);
                            }
                        }
                        Err(error) => {
                            self.status = None;
                            self.notify_error(format!("状态响应异常：{error}"));
                        }
                    },
                    Err(error) => {
                        self.status = None;
                        self.backend_error = Some(friendly_error(&error));
                        if let BackendError::Disconnected { .. } = &error {
                            self.backend = None;
                        }
                    }
                }
            }
            UiMessage::Config(result) => {
                self.config_busy = false;
                match result {
                    Ok(value) => match ConfigSnapshot::from_value(&value) {
                        Ok(snapshot) => {
                            self.config = Some(snapshot);
                            if self.effective_path().is_some() {
                                if self.resources.is_none() {
                                    self.refresh_resources(cx);
                                }
                                if self.page == Page::Clean && self.clean_categories.is_none() {
                                    self.refresh_clean(cx);
                                }
                            }
                        }
                        Err(error) => self.notify_error(format!("配置响应异常：{error}")),
                    },
                    Err(error) => self.notify_error_from(&error),
                }
            }
            UiMessage::Resources(result) => {
                self.resources_busy = false;
                match result {
                    Ok(value) => match ResourceTier::from_values(&value) {
                        Ok(rows) => self.resources = Some(rows),
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => {
                        if self.page == Page::Install {
                            self.resources = None;
                        }
                        self.notify_error_from(&error);
                    }
                }
            }
            UiMessage::SetupCheck(result) => {
                self.setup_busy = false;
                match result {
                    Ok(value) => match SetupStatus::from_value(&value) {
                        Ok(status) => self.setup = Some(status),
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => self.notify_error_from(&error),
                }
            }
            UiMessage::Clean(result) => {
                self.clean_busy = false;
                match result {
                    Ok(value) => match crate::model::parse_clean_categories(&value) {
                        Ok(categories) => {
                            let valid: Vec<&str> = categories
                                .iter()
                                .flat_map(|category| category.targets.iter())
                                .filter(|target| !target.empty && target.blocked.is_none())
                                .map(|target| target.key.as_str())
                                .collect();
                            self.selected_clean
                                .retain(|key| valid.iter().any(|valid| *valid == key));
                            self.clean_categories = Some(categories);
                        }
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => {
                        self.clean_categories = None;
                        self.notify_error_from(&error);
                    }
                }
            }
            UiMessage::CleanDone(result) => {
                self.clean_busy = false;
                match result {
                    Ok(_) => {
                        self.notify_ok("清理完成");
                        self.selected_clean.clear();
                    }
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_clean(cx);
                self.refresh_status(cx);
            }
            UiMessage::SetupDone(result) => {
                self.setup_running = false;
                self.progress = None;
                match result {
                    Ok(_) => self.notify_ok("Linux 运行环境安装完成"),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_setup(cx);
                self.refresh_config(cx);
                self.refresh_status(cx);
                self.refresh_resources(cx);
            }
            UiMessage::Launch(result) => {
                self.launching = false;
                match result {
                    Ok(_) => self.notify_ok("已通过 run_ww 启动游戏"),
                    Err(error) => {
                        let code = crate::model::error_code(&error);
                        self.notify_error_from(&error);
                        if code == Some("runtime_not_found") || code == Some("game_path_missing") {
                            self.navigate(Page::Install, cx);
                        }
                    }
                }
            }
            UiMessage::Log(result) => {
                self.log_busy = false;
                match result {
                    Ok(value) => match LogLookup::from_value(&value) {
                        Ok(lookup) => {
                            self.log_lookup = Some(lookup.clone());
                            self.modal = Modal::Log(lookup);
                        }
                        Err(error) => self.notify_error(error),
                    },
                    Err(error) => self.notify_error_from(&error),
                }
            }
            UiMessage::ConfigSet(result) | UiMessage::ConfigReset(result) => {
                self.config_mutating = false;
                match result {
                    Ok(_) => self.notify_ok("ww-manager 配置已更新"),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_config(cx);
                self.refresh_status(cx);
            }
            UiMessage::TierAction { tier, result } => {
                self.tier_busy = None;
                match result {
                    Ok(_) => self.notify_ok(format!("{tier} 画质包操作完成")),
                    Err(error) => self.notify_error_from(&error),
                }
                self.progress = None;
                self.refresh_resources(cx);
                self.refresh_status(cx);
            }
            UiMessage::Checkout(result) => {
                self.checkout_busy = false;
                self.progress = None;
                match result {
                    Ok(_) => self.notify_ok("服务器切换操作完成"),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_status(cx);
            }
            UiMessage::GameJob { label, result } => {
                self.game_job = None;
                self.progress = None;
                match result {
                    Ok(_) => self.notify_ok(format!("{label}完成")),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_status(cx);
                self.refresh_setup(cx);
                self.refresh_resources(cx);
            }
            UiMessage::Incremental { action, result } => {
                self.incremental_busy = None;
                self.progress = None;
                match result {
                    Ok(_) => self.notify_ok(if action == "apply" {
                        "增量更新已应用".to_string()
                    } else {
                        "增量更新包预下载完成".to_string()
                    }),
                    Err(error) => self.notify_error_from(&error),
                }
                self.refresh_status(cx);
                self.refresh_resources(cx);
            }
            UiMessage::ToolUpdate(result) => {
                self.tool_updating = false;
                match result {
                    Ok(value) => {
                        let success = value
                            .get("success")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        if success {
                            self.notify_ok("ww-manager 更新完成，正在重连后端");
                            self.reconnect_backend(cx);
                        } else {
                            let method = value
                                .get("method")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown");
                            let reason = value
                                .get("reason")
                                .and_then(Value::as_str)
                                .unwrap_or("请查看运行日志");
                            self.notify_error(format!(
                                "ww-manager 更新未完成（{method}）：{reason}"
                            ));
                        }
                    }
                    Err(error) => self.notify_error_from(&error),
                }
                cx.notify();
            }
        }
    }

    pub fn apply_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::Ready { version, .. } => {
                self.last_log = Some(format!("ww-manager {version} 已就绪"));
            }
            BackendEvent::Log { message, .. } => {
                if !message.trim().is_empty() {
                    self.last_log = Some(message);
                }
            }
            BackendEvent::Progress {
                label,
                completed,
                total,
                state,
                ..
            } => {
                if state == "removed" {
                    self.progress = None;
                } else {
                    self.progress = Some(ProgressView {
                        label,
                        completed,
                        total,
                    });
                }
            }
            BackendEvent::Disconnected { message } => {
                self.backend_error = Some(message.clone());
                self.backend = None;
                self.status_busy = false;
                self.config_busy = false;
                self.resources_busy = false;
                self.setup_busy = false;
                self.clean_busy = false;
                self.launching = false;
                self.checkout_busy = false;
                self.game_job = None;
                self.incremental_busy = None;
                self.tool_updating = false;
                self.setup_running = false;
                self.tier_busy = None;
                self.status = None;
                self.notify_error(format!("与 ww-manager 的连接已断开：{message}"));
            }
            BackendEvent::ProtocolError { message, .. } => {
                self.last_log = Some(format!("协议警告：{message}"));
            }
        }
    }
}

fn spawn_status(client: BackendClient, tx: Sender<UiMessage>, path: Option<PathBuf>) {
    thread::spawn(move || {
        let result = client.status(path.as_deref());
        let _ = tx.send(UiMessage::Status(result));
    });
}

fn spawn_config(client: BackendClient, tx: Sender<UiMessage>) {
    thread::spawn(move || {
        let result = client.config_list();
        let _ = tx.send(UiMessage::Config(result));
    });
}

pub fn asset(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("assets")
        .join(relative)
}

pub fn server_label(server: Option<&str>) -> &'static str {
    let Some(server) = server else {
        return "未检测";
    };
    crate::model::server_name(server)
}

fn shuffle(order: &mut [usize]) {
    let mut seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    for i in (1..order.len()).rev() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let j = (seed % (i as u64 + 1)) as usize;
        order.swap(i, j);
    }
}
