use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, OnceLock, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Hsla, SharedString, Window, rgba};
use serde_json::Value;
use ww_launcher::backend::{BackendClient, BackendConfig, BackendError, BackendEvent};
use ww_launcher::managed;

use crate::model::{
    APPLY_POLICY_IMMEDIATE, APPLY_POLICY_WAIT, AppSettings, CleanCategory, ConfigSnapshot,
    LogLookup, RealStatus, ResourceTier, UpdateCheck, friendly_error,
};
use crate::motion;
use crate::onboarding::OnboardingState;
use crate::runtime::{self, SetupOptions};
use crate::theme::{
    Palette, builtin_theme, extract_palette, fallback_palette, palette_from_rgb,
    palette_from_theme, parse_hex_color,
};
use crate::transfer::{self, DownloadCheckpoint, TransferProgress, UpdatePlan};
use crate::wallpaper::{self, CustomImage, WallpaperPackStatus, WallpaperProgress};

pub const SANS: &str = "Noto Sans CJK SC";
pub const DATA_FONT: &str = "JetBrainsMono NF";

static FONTS: OnceLock<RwLock<(SharedString, SharedString)>> = OnceLock::new();

fn font_slot() -> &'static RwLock<(SharedString, SharedString)> {
    FONTS.get_or_init(|| RwLock::new((SharedString::from(SANS), SharedString::from(DATA_FONT))))
}

pub fn sync_fonts(settings: &AppSettings) {
    let ui = if settings.ui_font.trim().is_empty() {
        SANS.to_string()
    } else {
        settings.ui_font.clone()
    };
    let data = if settings.data_font.trim().is_empty() {
        DATA_FONT.to_string()
    } else {
        settings.data_font.clone()
    };
    if let Ok(mut slot) = font_slot().write() {
        *slot = (SharedString::from(ui), SharedString::from(data));
    }
}

pub fn ui_font() -> SharedString {
    font_slot()
        .read()
        .map(|slot| slot.0.clone())
        .unwrap_or_else(|_| SharedString::from(SANS))
}

pub fn data_font() -> SharedString {
    font_slot()
        .read()
        .map(|slot| slot.1.clone())
        .unwrap_or_else(|_| SharedString::from(DATA_FONT))
}

pub fn load_system_fonts() -> Vec<String> {
    let mut families = BTreeSet::new();
    for fallback in [SANS, DATA_FONT] {
        families.insert(fallback.to_string());
    }
    if let Ok(output) = std::process::Command::new("fc-list")
        .args([":", "family"])
        .output()
    {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some(first) = line.split(',').next() {
                let name = first.trim();
                if !name.is_empty() {
                    families.insert(name.to_string());
                }
            }
        }
    }
    families.into_iter().collect()
}

static BLUR_FAILURES: OnceLock<std::sync::Mutex<HashSet<u64>>> = OnceLock::new();

fn blur_failures() -> &'static std::sync::Mutex<HashSet<u64>> {
    BLUR_FAILURES.get_or_init(|| std::sync::Mutex::new(HashSet::new()))
}

fn remember_blur_failure(key: u64) {
    if let Ok(mut failures) = blur_failures().lock() {
        failures.insert(key);
    }
}

pub fn blurred_wallpaper_path(path: &Path, sigma: u8) -> Option<PathBuf> {
    if sigma == 0 {
        return Some(path.to_path_buf());
    }
    let cache_base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".cache")
        });
    let cache_dir = cache_base.join("ww-launcher").join("blur");
    let meta = fs::metadata(path).ok();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    sigma.hash(&mut hasher);
    if let Some(meta) = &meta {
        meta.len().hash(&mut hasher);
        meta.modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|time| time.as_secs())
            .hash(&mut hasher);
    }
    let cache_key = hasher.finish();
    if blur_failures()
        .lock()
        .map(|failures| failures.contains(&cache_key))
        .unwrap_or(false)
    {
        return None;
    }
    let target = cache_dir.join(format!("{cache_key:016x}.png"));
    if target.exists() {
        return Some(target);
    }
    if fs::create_dir_all(&cache_dir).is_err() {
        remember_blur_failure(cache_key);
        return None;
    }
    let image = match image::open(path) {
        Ok(image) => image,
        Err(_) => {
            remember_blur_failure(cache_key);
            return None;
        }
    };
    let resized = if image.width() > 1920 || image.height() > 1080 {
        image.thumbnail(1920, 1080)
    } else {
        image
    };
    let blurred = image::imageops::blur(&resized.to_rgba8(), sigma as f32);
    if image::DynamicImage::ImageRgba8(blurred)
        .save(&target)
        .is_err()
    {
        remember_blur_failure(cache_key);
        return None;
    }
    Some(target)
}
const BACKEND_POLL_INTERVAL: Duration = Duration::from_millis(80);
const WAVE_INTERVAL: Duration = Duration::from_millis(40);
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(300);
const TOAST_DURATION: Duration = Duration::from_millis(3200);
const ACTIVITY_LINGER: Duration = Duration::from_millis(2800);
pub const TIER_LABELS: [(&str, &str); 3] = [("SD", "流畅"), ("HD", "高清"), ("UHD", "极致")];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Install,
    Clean,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Runtime,
    Maintenance,
    Config,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ProgressStyle {
    MaterialLine,
    WaterFill,
}

#[derive(Clone)]
pub struct Wallpaper {
    pub key: String,
    pub title: String,
    pub subtitle: String,
    pub path: PathBuf,
    pub palette: Palette,
    pub palette_ready: bool,
}

#[derive(Clone)]
pub struct Server {
    pub key: &'static str,
    pub name: &'static str,
    pub version: String,
    pub color: Hsla,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogTone {
    Default,
    Command,
    Success,
    Warn,
    Error,
}

#[derive(Clone)]
pub struct LogLine {
    pub message: String,
    pub time: String,
    pub tone: LogTone,
}

#[derive(Clone)]
pub struct ProgressView {
    pub kind: Option<String>,
    pub label: String,
    pub completed: f64,
    pub total: Option<f64>,
    pub speed: Option<f64>,
    pub seq: u64,
    pub file: Option<String>,
    pub action: Option<String>,
    pub downloading: Option<bool>,
}

impl ProgressView {
    pub fn indeterminate(label: impl Into<String>) -> Self {
        Self {
            kind: None,
            label: label.into(),
            completed: 0.0,
            total: None,
            speed: None,
            seq: 0,
            file: None,
            action: None,
            downloading: Some(false),
        }
    }

    pub fn determinate(&self) -> bool {
        self.total.is_some_and(|total| total > 0.0)
    }

    pub fn percent(&self) -> f64 {
        match self.total.filter(|total| *total > 0.0) {
            Some(total) => ((self.completed / total) * 100.0).clamp(0.0, 100.0),
            None => 0.0,
        }
    }

    pub fn is_processing(&self) -> bool {
        match self.downloading {
            Some(downloading) => !downloading,
            None => {
                matches!(
                    self.kind.as_deref(),
                    Some("overall" | "stage_overall" | "stage_group")
                ) || (self.kind.is_none() && is_processing_label(&self.label))
            }
        }
    }

    pub fn is_overall(&self) -> bool {
        matches!(
            self.kind.as_deref(),
            Some("download_overall" | "stage_overall" | "overall")
        ) || self.label == "Total Download"
    }

    pub fn is_stage_group(&self) -> bool {
        self.kind.as_deref() == Some("stage_group")
    }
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
    StopGame,
}

#[derive(Clone)]
pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    pub confirm_label: String,
    pub danger: bool,
    pub action: ConfirmAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MetaField {
    LaunchCommand,
    ProtonVersion,
    ProtonDir,
    PrefixPath,
    EnvVars,
    Resolution,
    ExtraArgs,
}

impl MetaField {
    pub fn title(self) -> &'static str {
        match self {
            Self::LaunchCommand => "自定义启动命令",
            Self::ProtonVersion => "dwproton 版本",
            Self::ProtonDir => "dwproton 目录",
            Self::PrefixPath => "Prefix 路径",
            Self::EnvVars => "自定义环境变量",
            Self::Resolution => "分辨率",
            Self::ExtraArgs => "额外游戏参数",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::LaunchCommand => {
                "留空时使用内建 dwproton 启动；填写后改为执行该命令（由 /bin/sh -c 解析）。"
            }
            Self::ProtonVersion => "填写具体 dwproton 版本号，或填写 latest 使用最新版本。",
            Self::ProtonDir => "可选：直接指定已解压的 dwproton 目录，留空时自动检测与下载。",
            Self::PrefixPath => "可选：Wine prefix 目录，留空时使用 $WW_LINUX_HOME/prefix。",
            Self::EnvVars => "KEY=VALUE，可用换行或分号分隔多条；在启动游戏时注入。",
            Self::Resolution => "留空由游戏决定，或填写例如 1920x1080。",
            Self::ExtraArgs => "按 shell 规则拆分后追加给游戏可执行文件，例如 -windowed -dx12。",
        }
    }

    pub fn value(self, settings: &AppSettings) -> String {
        match self {
            Self::LaunchCommand => settings.launch_command.clone(),
            Self::ProtonVersion => settings.proton_version.clone(),
            Self::ProtonDir => settings.proton_dir.clone(),
            Self::PrefixPath => settings.prefix_path.clone(),
            Self::EnvVars => settings.env_vars.clone(),
            Self::Resolution => settings.resolution.clone(),
            Self::ExtraArgs => settings.extra_args.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FontTarget {
    Ui,
    Data,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UpdateMirrorField {
    Github,
    Pypi,
}

pub enum Modal {
    None,
    Confirm(ConfirmDialog),
    EditConfig { key: String, description: String },
    EditGameDir,
    EditMeta(MetaField),
    Log(LogLookup),
    Wallpaper,
    WallpaperPath,
    Backend,
    FontPicker(FontTarget),
    EditThemeColor,
    EditUpdateMirror(UpdateMirrorField),
    Onboarding,
}

pub enum UiMessage {
    Status(Result<Value, BackendError>),
    Config(Result<Value, BackendError>),
    Resources(Result<Value, BackendError>),
    Clean(Result<Value, BackendError>),
    CleanDone(Result<Value, BackendError>),
    SetupDone(Result<runtime::SetupOutcome, String>),
    RuntimeLog(String),
    GameLog(String),
    Cancel(Result<Value, BackendError>),
    Launch(Result<runtime::LaunchInfo, String>),
    GameStop(Result<usize, String>),
    Log(Result<Value, BackendError>),
    ConfigSet(Result<Value, BackendError>),
    ConfigReset(Result<Value, BackendError>),
    UpdateCheck(Result<Value, BackendError>),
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
    ResumeDownload(Result<Value, BackendError>),
    ToolUpdate(Result<Value, BackendError>),
    WallpaperProgress(WallpaperProgress),
    WallpaperLog {
        level: &'static str,
        message: String,
    },
    WallpaperFetch(Result<WallpaperPackStatus, String>),
    WallpaperRemoved(Result<WallpaperPackStatus, String>),
    WallpaperPicked {
        kind: String,
        result: Result<Option<PathBuf>, String>,
    },
    LauncherUpdate(Result<String, String>),
    ToolUpdateLog {
        level: &'static str,
        message: String,
    },
    OnboardingBackendLog {
        level: &'static str,
        message: String,
    },
    OnboardingBackendDone(Result<String, String>),
    OnboardingDirPicked(Result<Option<PathBuf>, String>),
}

#[derive(Clone)]
pub enum LauncherUpdateInfo {
    UpToDate(String),
    Available(String),
    Failed(String),
}

pub struct LauncherView {
    pub wallpapers: Vec<Wallpaper>,
    pub builtin_wallpapers: Vec<Wallpaper>,
    pub wallpaper_pack: WallpaperPackStatus,
    pub custom_images: Vec<CustomImage>,
    pub palette_cache: HashMap<String, Palette>,
    pub wallpaper_busy: bool,
    pub wallpaper_progress: Option<WallpaperProgress>,
    pub wallpaper_pick_busy: bool,
    pub wallpaper_cancel: Arc<AtomicBool>,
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
    pub nav_menu_open: bool,
    pub page: Page,
    pub previous_page: Option<Page>,
    pub page_anim_seq: u64,
    pub previous_settings_tab: Option<SettingsTab>,
    pub settings_tab_anim_seq: u64,
    pub bezier_drag: Option<usize>,
    pub bezier_chart_rect: Rc<Cell<(f32, f32, f32, f32)>>,
    pub system_fonts: Vec<String>,
    pub settings_tab: SettingsTab,
    pub settings: AppSettings,
    pub settings_dirty: bool,
    pub backend: Option<BackendClient>,
    pub backend_error: Option<String>,
    pub status: Option<RealStatus>,
    pub config: Option<ConfigSnapshot>,
    pub resources: Option<Vec<ResourceTier>>,
    pub setup: Option<runtime::RuntimeStatus>,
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
    pub game_running: bool,
    pub stopping_game: bool,
    pub game_launch_started: Option<Instant>,
    pub checkout_busy: bool,
    pub checkout_target: Option<String>,
    pub game_job: Option<String>,
    pub game_job_kind: Option<&'static str>,
    pub incremental_busy: Option<String>,
    pub resume_busy: bool,
    pub pending_download: Option<DownloadCheckpoint>,
    pub resume_prompt_open: bool,
    pub last_checkpoint_save: Option<Instant>,
    pub update_plan: UpdatePlan,
    pub plan_identity: String,
    pub plan_auto_apply_attempted: bool,
    pub plan_dismissed: bool,
    pub last_plan_check: Option<Instant>,
    pub tool_updating: bool,
    pub update_check: Option<UpdateCheck>,
    pub update_check_busy: bool,
    pub manual_update_check: bool,
    pub last_update_check: Option<Instant>,
    pub launcher_update_busy: bool,
    pub launcher_update: Option<LauncherUpdateInfo>,
    pub tier_busy: Option<String>,
    pub modal: Modal,
    pub onboarding: OnboardingState,
    pub onboarding_dismissed: bool,
    pub onboarding_input: Entity<InputState>,
    pub backend_install_running: bool,
    pub backend_install_cancel: Arc<AtomicBool>,
    pub onboarding_pick_busy: bool,
    pub setup_cancel: Arc<AtomicBool>,
    pub text_input: Entity<InputState>,
    pub font_search: Entity<InputState>,
    pub slider_brightness: Entity<SliderState>,
    pub slider_blur: Entity<SliderState>,
    pub slider_glass: Entity<SliderState>,
    pub slider_speed: Entity<SliderState>,
    pub ui_tx: Sender<UiMessage>,
    pub last_log: Option<String>,
    pub logs: VecDeque<LogLine>,
    pub activity_error: bool,
    pub activity_visible_until: Option<Instant>,
    pub activity_leaving_until: Option<Instant>,
    pub activity_hidden: bool,
    pub activity_anim_seq: u64,
    pub cancel_requested: bool,
    pub progress: Option<ProgressView>,
    pub progress_tasks: HashMap<u64, ProgressView>,
    pub progress_seen_overall: bool,
    pub progress_seq: u64,
    pub wave_phase: f32,
    pub toast: Option<Toast>,
    pub toast_seq: u64,
    pub confirm_remember: bool,
}

impl LauncherView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let specs = [
            ("night", "夜潮", "原创默认 · 月升", "wallpapers/night.png"),
            ("jade", "翠潮", "原创默认 · 汐林", "wallpapers/jade.png"),
            ("amber", "余晖", "原创默认 · 熔金", "wallpapers/amber.png"),
        ];
        let builtin_wallpapers: Vec<Wallpaper> = specs
            .iter()
            .map(|(key, title, subtitle, rel)| {
                let path = asset(rel);
                let palette = builtin_theme(key)
                    .map(|theme| palette_from_theme(&theme))
                    .unwrap_or_else(|| extract_palette(&path));
                Wallpaper {
                    key: (*key).to_string(),
                    title: (*title).to_string(),
                    subtitle: (*subtitle).to_string(),
                    path,
                    palette,
                    palette_ready: true,
                }
            })
            .collect();
        let settings = AppSettings::load();
        let pending_download = transfer::load_pending();
        let resume_prompt_open = pending_download.is_some();
        let initial_key = settings.wallpaper.clone();
        let wallpaper_pack = wallpaper::status();
        let custom_images = wallpaper::collect_custom_images(
            settings.custom_wallpaper_kind.as_deref(),
            settings.custom_wallpaper_path.as_deref(),
        );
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
        let onboarding_input = cx.new(|cx| InputState::new(window, cx));
        let font_search = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&font_search, |_: &mut Self, _, _: &InputEvent, cx| {
            cx.notify();
        })
        .detach();
        cx.subscribe(
            &onboarding_input,
            |this: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.onboarding.use_picked = false;
                    cx.notify();
                }
            },
        )
        .detach();
        let slider_brightness = cx.new(|_| {
            SliderState::new()
                .min(20.)
                .max(100.)
                .step(1.)
                .default_value(settings.background_brightness as f32)
        });
        let slider_blur = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(24.)
                .step(2.)
                .default_value(settings.background_blur as f32)
        });
        let slider_glass = cx.new(|_| {
            SliderState::new()
                .min(30.)
                .max(100.)
                .step(1.)
                .default_value(settings.glass_opacity as f32)
        });
        let slider_speed = cx.new(|_| {
            SliderState::new()
                .min(50.)
                .max(200.)
                .step(5.)
                .default_value(settings.tab_animation_speed as f32)
        });
        cx.subscribe(
            &slider_brightness,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.background_brightness = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.background_brightness = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_blur,
            |this: &mut Self, _, event: &SliderEvent, cx| {
                if let SliderEvent::Release(value) = event {
                    this.settings.background_blur = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_glass,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.glass_opacity = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.glass_opacity = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &slider_speed,
            |this: &mut Self, _, event: &SliderEvent, cx| match event {
                SliderEvent::Change(value) => {
                    this.settings.tab_animation_speed = value.start().round() as u8;
                    cx.notify();
                }
                SliderEvent::Release(value) => {
                    this.settings.tab_animation_speed = value.start().round() as u8;
                    if let Err(error) = this.settings.save() {
                        this.notify_error(error);
                    }
                    cx.notify();
                }
            },
        )
        .detach();
        let settings_tab = SettingsTab::Appearance;
        sync_fonts(&settings);

        let builtin_count = builtin_wallpapers.len();
        let mut view = Self {
            wallpapers: builtin_wallpapers.clone(),
            builtin_wallpapers,
            wallpaper_pack,
            custom_images,
            palette_cache: HashMap::new(),
            wallpaper_busy: false,
            wallpaper_progress: None,
            wallpaper_pick_busy: false,
            wallpaper_cancel: Arc::new(AtomicBool::new(false)),
            order: (0..builtin_count).collect(),
            order_pos: 0,
            current: 0,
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
            nav_menu_open: false,
            page,
            previous_page: None,
            page_anim_seq: 0,
            previous_settings_tab: None,
            settings_tab_anim_seq: 0,
            bezier_drag: None,
            bezier_chart_rect: Rc::new(Cell::new((0.0, 0.0, 0.0, 0.0))),
            system_fonts: Vec::new(),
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
            game_running: false,
            stopping_game: false,
            game_launch_started: None,
            checkout_busy: false,
            checkout_target: None,
            game_job: None,
            game_job_kind: None,
            incremental_busy: None,
            resume_busy: false,
            pending_download,
            resume_prompt_open,
            last_checkpoint_save: None,
            update_plan: UpdatePlan::default(),
            plan_identity: String::new(),
            plan_auto_apply_attempted: false,
            plan_dismissed: false,
            last_plan_check: None,
            tool_updating: false,
            update_check: None,
            update_check_busy: false,
            manual_update_check: false,
            last_update_check: None,
            launcher_update_busy: false,
            launcher_update: None,
            tier_busy: None,
            modal: Modal::None,
            onboarding: OnboardingState::default(),
            onboarding_dismissed: false,
            onboarding_input,
            backend_install_running: false,
            backend_install_cancel: Arc::new(AtomicBool::new(false)),
            onboarding_pick_busy: false,
            setup_cancel: Arc::new(AtomicBool::new(false)),
            text_input,
            font_search,
            slider_brightness,
            slider_blur,
            slider_glass,
            slider_speed,
            ui_tx,
            last_log: None,
            logs: VecDeque::new(),
            activity_error: false,
            activity_visible_until: None,
            activity_leaving_until: None,
            activity_hidden: false,
            activity_anim_seq: 0,
            cancel_requested: false,
            progress: None,
            progress_tasks: HashMap::new(),
            progress_seen_overall: false,
            progress_seq: 0,
            wave_phase: 0.0,
            toast: None,
            toast_seq: 0,
            confirm_remember: false,
        };
        view.rebuild_wallpaper_pool(initial_key.as_deref());

        if let Some(error) = view.backend_error.clone() {
            view.push_log("ww-manager", "error", format!("后端启动失败：{error}"));
        }
        if view.backend.is_some() {
            view.refresh_status(cx);
            view.refresh_config(cx);
            if page == Page::Install {
                view.refresh_resources(cx);
            }
            if page == Page::Clean && view.effective_path().is_some() {
                view.refresh_clean(cx);
            }
        }
        view.refresh_setup(cx);
        view.check_updates(cx);
        view.maybe_open_onboarding(window, cx);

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
                        if !this.update_check_busy
                            && this
                                .last_update_check
                                .is_none_or(|last| last.elapsed() >= UPDATE_CHECK_INTERVAL)
                        {
                            this.check_updates(cx);
                        }
                    }
                    if this
                        .last_plan_check
                        .is_none_or(|last| last.elapsed() >= Duration::from_secs(1))
                    {
                        this.last_plan_check = Some(Instant::now());
                        if this.refresh_update_plan_state() {
                            dirty = true;
                        }
                    }
                    if this.update_plan.available
                        && this.update_plan.ready
                        && !this.plan_is_predownload()
                        && !this.plan_auto_apply_attempted
                        && this.backend.is_some()
                        && this.status.is_some()
                        && this.pending_download.is_none()
                        && !this.game_running
                        && !this.launching
                        && !this.stopping_game
                        && !this.setup_running
                        && !this.wallpaper_busy
                        && !this.clean_busy
                        && !this.checkout_busy
                        && !this.resume_busy
                        && this.tier_busy.is_none()
                        && this.game_job.is_none()
                        && this.incremental_busy.is_none()
                    {
                        this.plan_auto_apply_attempted = true;
                        this.install_ready_plan(cx);
                        dirty = true;
                    }
                    if let Some(toast) = &this.toast
                        && Instant::now() >= toast.expires
                    {
                        this.toast = None;
                        dirty = true;
                    }
                    if !this.logs.is_empty() {
                        if this.activity_engaged() {
                            if this.activity_visible_until.take().is_some()
                                || this.activity_leaving_until.take().is_some()
                            {
                                dirty = true;
                            }
                        } else if this.activity_error {
                            this.activity_visible_until = None;
                            this.activity_leaving_until = None;
                        } else {
                            let deadline = *this
                                .activity_visible_until
                                .get_or_insert_with(|| Instant::now() + ACTIVITY_LINGER);
                            if Instant::now() >= deadline {
                                let leave = if let Some(leave) = this.activity_leaving_until {
                                    leave
                                } else {
                                    let leave = Instant::now() + Duration::from_millis(360);
                                    this.activity_leaving_until = Some(leave);
                                    this.activity_anim_seq = this.activity_anim_seq.wrapping_add(1);
                                    dirty = true;
                                    leave
                                };
                                if Instant::now() >= leave {
                                    this.logs.clear();
                                    this.activity_visible_until = None;
                                    this.activity_leaving_until = None;
                                    this.activity_hidden = true;
                                    this.activity_anim_seq = this.activity_anim_seq.wrapping_add(1);
                                    dirty = true;
                                }
                            }
                        }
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
                    let path = this.effective_path();
                    let was_running = this.game_running;
                    let running = path
                        .as_ref()
                        .is_some_and(|path| runtime::game_running(path, &this.settings));
                    if running != this.game_running {
                        this.game_running = running;
                        dirty = true;
                    }
                    if was_running
                        && !running
                        && !this.stopping_game
                        && !this.launching
                        && let Some(path) = path
                        && runtime::take_restart_lock(&path)
                    {
                        this.push_log("launcher", "info", "检测到热补丁重启标记，正在重新启动游戏");
                        this.launch_game(cx);
                        dirty = true;
                    }
                    if running {
                        if this.launching {
                            this.launching = false;
                            this.game_launch_started = None;
                            dirty = true;
                        }
                    } else if this.launching
                        && this
                            .game_launch_started
                            .is_some_and(|started| started.elapsed() > Duration::from_secs(25))
                    {
                        this.launching = false;
                        this.game_launch_started = None;
                        this.push_log("launcher", "warning", "未检测到游戏主进程，请查看运行日志");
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
        let base = if self.settings.theme_mode == "custom" {
            parse_hex_color(&self.settings.theme_color)
                .map(palette_from_rgb)
                .unwrap_or_else(|| self.wallpapers[self.current].palette)
        } else {
            self.wallpapers[self.current].palette
        };
        base.with_glass(self.settings.glass_opacity)
    }

    pub fn modal_is_none(&self) -> bool {
        matches!(self.modal, Modal::None)
    }

    pub fn current_wallpaper_key(&self) -> Option<String> {
        self.wallpapers.get(self.current).map(|w| w.key.clone())
    }

    fn compose_wallpapers(&self) -> Vec<Wallpaper> {
        if self.settings.wallpaper_source == "custom" && !self.custom_images.is_empty() {
            return self
                .custom_images
                .iter()
                .map(|image| {
                    let key = format!("custom:{}", image.path.display());
                    let palette = self
                        .palette_cache
                        .get(&key)
                        .copied()
                        .unwrap_or_else(fallback_palette);
                    let title = image
                        .path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .filter(|stem| !stem.is_empty())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| image.name.clone());
                    let palette_ready = self.palette_cache.contains_key(&key);
                    Wallpaper {
                        key,
                        title,
                        subtitle: "自定义背景".into(),
                        path: image.path.clone(),
                        palette,
                        palette_ready,
                    }
                })
                .collect();
        }
        if let Some(items) = crate::ops::installed_wallpaper_pack_items(&self.wallpaper_pack) {
            return items
                .into_iter()
                .map(|item| {
                    let palette = item.theme.as_ref().map(palette_from_theme);
                    Wallpaper {
                        key: format!("pack:{}", item.id),
                        title: item.title.clone(),
                        subtitle: item.tab.clone(),
                        path: item.path.clone(),
                        palette: palette.unwrap_or_else(fallback_palette),
                        palette_ready: item.theme.is_some(),
                    }
                })
                .collect();
        }
        self.builtin_wallpapers.clone()
    }

    pub(crate) fn rebuild_wallpaper_pool(&mut self, preferred: Option<&str>) {
        if self.settings.wallpaper_source == "custom" && self.custom_images.is_empty() {
            self.settings.wallpaper_source = "official".into();
            self.settings.wallpaper = None;
            let _ = self.settings.save();
        }
        let preferred = preferred
            .map(ToString::to_string)
            .or_else(|| self.settings.wallpaper.clone());
        let pool = self.compose_wallpapers();
        let current = preferred
            .as_deref()
            .and_then(|key| pool.iter().position(|wallpaper| wallpaper.key == key))
            .unwrap_or(0);
        self.wallpapers = pool;
        self.order = (0..self.wallpapers.len()).collect();
        self.current = current.min(self.wallpapers.len().saturating_sub(1));
        self.order_pos = self.current;
        self.idle_secs = 0;
        self.settings.wallpaper = self.wallpapers.get(self.current).map(|w| w.key.clone());
        let _ = self.settings.save();
        self.ensure_current_palette();
    }

    fn ensure_current_palette(&mut self) {
        let Some(wallpaper) = self.wallpapers.get(self.current) else {
            return;
        };
        if wallpaper.palette_ready {
            return;
        }
        let key = wallpaper.key.clone();
        let path = wallpaper.path.clone();
        let palette = if let Some(palette) = self.palette_cache.get(&key).copied() {
            palette
        } else {
            let palette = extract_palette(&path);
            self.palette_cache.insert(key.clone(), palette);
            palette
        };
        if let Some(wallpaper) = self.wallpapers.get_mut(self.current) {
            wallpaper.palette = palette;
            wallpaper.palette_ready = true;
        }
    }

    fn apply_custom_wallpaper(
        &mut self,
        kind: &str,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (next, images) = crate::ops::prepare_custom_wallpaper(&self.settings, kind, raw)?;
        next.save()?;
        self.settings = next;
        self.custom_images = images;
        self.rebuild_wallpaper_pool(None);
        let message = if kind == "directory" {
            format!(
                "已选择自定义背景目录（{} 张图片）",
                self.custom_images.len()
            )
        } else if let Some(image) = self.custom_images.first() {
            format!("已选择自定义背景图片：{}", image.name)
        } else {
            "已选择自定义背景图片".to_string()
        };
        self.notify_ok(message);
        cx.notify();
        Ok(())
    }

    pub fn apply_custom_wallpaper_path(
        &mut self,
        raw: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let resolved = wallpaper::resolve_user_path(raw);
        let path =
            fs::canonicalize(&resolved).map_err(|_| "找不到选择的图片或目录。".to_string())?;
        let kind = if path.is_dir() { "directory" } else { "file" };
        self.apply_custom_wallpaper(kind, &path.to_string_lossy(), cx)
    }

    pub fn start_wallpaper_picker(&mut self, kind: &str, cx: &mut Context<Self>) {
        if self.wallpaper_pick_busy || self.wallpaper_busy {
            return;
        }
        self.wallpaper_pick_busy = true;
        let tx = self.ui_tx.clone();
        let kind = kind.to_string();
        let kind_for_thread = kind.clone();
        thread::spawn(move || {
            let result = wallpaper::pick_dialog(&kind_for_thread);
            let _ = tx.send(UiMessage::WallpaperPicked { kind, result });
        });
        cx.notify();
    }

    pub fn open_wallpaper_manager(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::Wallpaper;
        cx.notify();
    }

    pub fn open_font_picker(
        &mut self,
        target: FontTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.system_fonts.is_empty() {
            self.system_fonts = load_system_fonts();
        }
        self.font_search.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::FontPicker(target), cx);
    }

    pub fn select_font(&mut self, target: FontTarget, family: String, cx: &mut Context<Self>) {
        match target {
            FontTarget::Ui => self.settings.ui_font = family,
            FontTarget::Data => self.settings.data_font = family,
        }
        sync_fonts(&self.settings);
        match self.settings.save() {
            Ok(()) => self.notify_ok("字体已更新"),
            Err(error) => self.notify_error(error),
        }
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn open_theme_color_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.settings.theme_color.clone();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditThemeColor, cx);
    }

    pub fn save_theme_color(&mut self, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        let Some(rgb) = parse_hex_color(&raw) else {
            self.notify_error("请输入有效的十六进制颜色，例如 #7FE0E6");
            cx.notify();
            return;
        };
        self.apply_theme_color(rgb, cx);
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn apply_theme_color(&mut self, rgb: [u8; 3], cx: &mut Context<Self>) {
        let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        self.settings.theme_mode = "custom".into();
        self.settings.theme_color = hex;
        if let Err(error) = self.settings.save() {
            self.notify_error(error);
        } else {
            self.notify_ok("主题色已更新");
        }
        cx.notify();
    }

    pub fn open_backend_manager(&mut self, cx: &mut Context<Self>) {
        self.open_modal(Modal::Backend, cx);
        if self.backend.is_some() && self.update_check.is_none() && !self.update_check_busy {
            self.check_updates(cx);
        }
    }

    pub fn open_github(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = std::process::Command::new("xdg-open")
            .arg("https://github.com/timetetng/wutheringwaves-cli-manager")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            self.notify_error(format!("无法打开 ww-manager 的 GitHub 项目：{error}"));
        }
        cx.notify();
    }

    pub fn start_tool_update(&mut self, cx: &mut Context<Self>) {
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
        let log_tx = self.ui_tx.clone();
        let config = managed::UpdateConfig::from_settings(
            &self.settings.update_channel,
            &self.settings.update_github_mirror,
            &self.settings.update_pypi_mirror,
        );
        let managed_backend = managed::is_managed(Path::new(&BackendConfig::default().program));
        thread::spawn(move || {
            let result = if managed_backend {
                let cancel = AtomicBool::new(false);
                let mut log = |level: &'static str, message: String| {
                    let _ = log_tx.send(UiMessage::ToolUpdateLog { level, message });
                };
                managed::update(&cancel, &config, &mut log)
                    .map(|version| {
                        serde_json::json!({
                            "success": true,
                            "method": "managed",
                            "version": version
                        })
                    })
                    .map_err(BackendError::Io)
            } else {
                client.update()
            };
            let _ = tx.send(UiMessage::ToolUpdate(result));
        });
        cx.notify();
    }

    pub fn open_update_mirror_editor(
        &mut self,
        field: UpdateMirrorField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = match field {
            UpdateMirrorField::Github => self.settings.update_github_mirror.clone(),
            UpdateMirrorField::Pypi => self.settings.update_pypi_mirror.clone(),
        };
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditUpdateMirror(field), cx);
    }

    pub fn save_update_mirror(&mut self, field: UpdateMirrorField, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        let normalized = match crate::model::normalize_mirror_url_input(&raw) {
            Ok(value) => value,
            Err(error) => {
                self.notify_error(error);
                cx.notify();
                return;
            }
        };
        match field {
            UpdateMirrorField::Github => self.settings.update_github_mirror = normalized,
            UpdateMirrorField::Pypi => self.settings.update_pypi_mirror = normalized,
        }
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok(match field {
                    UpdateMirrorField::Github => "已保存自定义 GitHub 代理前缀",
                    UpdateMirrorField::Pypi => "已保存自定义 PyPI 索引",
                });
                self.modal = Modal::None;
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn open_wallpaper_path_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .settings
            .custom_wallpaper_path
            .clone()
            .unwrap_or_default();
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.modal = Modal::WallpaperPath;
        cx.notify();
    }

    pub fn save_wallpaper_path(&mut self, cx: &mut Context<Self>) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        if raw.is_empty() {
            self.notify_error("请输入本地图片或目录路径");
            cx.notify();
            return;
        }
        match self.apply_custom_wallpaper_path(&raw, cx) {
            Ok(()) => {
                self.modal = Modal::Wallpaper;
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn set_wallpaper_source(&mut self, source: &str, cx: &mut Context<Self>) {
        let images = if source == "custom" {
            let images = wallpaper::collect_custom_images(
                self.settings.custom_wallpaper_kind.as_deref(),
                self.settings.custom_wallpaper_path.as_deref(),
            );
            if images.is_empty() {
                self.notify_error("还没有选择自定义背景的目录或图片");
                cx.notify();
                return;
            }
            images
        } else {
            Vec::new()
        };
        let mut next = self.settings.clone();
        next.wallpaper_source = source.to_string();
        next.wallpaper = None;
        if let Err(error) = next.save() {
            self.notify_error(error);
            cx.notify();
            return;
        }
        self.settings = next;
        if source == "custom" {
            self.custom_images = images;
        }
        self.rebuild_wallpaper_pool(None);
        cx.notify();
    }

    pub fn clear_custom_wallpaper(&mut self, cx: &mut Context<Self>) {
        let mut next = self.settings.clone();
        crate::ops::clear_custom_wallpaper(&mut next);
        if let Err(error) = next.save() {
            self.notify_error(error);
            cx.notify();
            return;
        }
        self.settings = next;
        self.custom_images.clear();
        self.rebuild_wallpaper_pool(None);
        self.notify_ok("已清除自定义背景");
        cx.notify();
    }

    pub fn start_wallpaper_fetch(&mut self, cx: &mut Context<Self>) {
        if self.wallpaper_busy {
            return;
        }
        self.wallpaper_busy = true;
        self.wallpaper_progress = None;
        self.wallpaper_cancel.store(false, Ordering::SeqCst);
        let tx = self.ui_tx.clone();
        let progress_tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let cancel = self.wallpaper_cancel.clone();
        thread::spawn(move || {
            let result = wallpaper::fetch_pack(
                cancel.as_ref(),
                |progress| {
                    let _ = progress_tx.send(UiMessage::WallpaperProgress(progress));
                },
                |level, message| {
                    let _ = log_tx.send(UiMessage::WallpaperLog { level, message });
                },
            );
            let _ = tx.send(UiMessage::WallpaperFetch(result));
        });
        cx.notify();
    }

    pub fn remove_wallpaper_pack(&mut self, cx: &mut Context<Self>) {
        if self.wallpaper_busy {
            return;
        }
        self.wallpaper_busy = true;
        self.wallpaper_progress = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = wallpaper::remove_pack();
            let _ = tx.send(UiMessage::WallpaperRemoved(result));
        });
        cx.notify();
    }

    pub fn activity_engaged(&self) -> bool {
        self.cancel_available()
            || self.launching
            || self.stopping_game
            || self.tool_updating
            || self.log_busy
            || self.resume_busy
            || self.progress.is_some()
    }

    pub fn clear_activity(&mut self, cx: &mut Context<Self>) {
        self.logs.clear();
        self.activity_error = false;
        self.activity_visible_until = None;
        self.activity_leaving_until = None;
        self.activity_hidden = true;
        self.activity_anim_seq = self.activity_anim_seq.wrapping_add(1);
        cx.notify();
    }

    pub fn push_log(&mut self, _source: &'static str, level: &str, message: impl Into<String>) {
        let message = message.into();
        let message = message.trim();
        if message.is_empty() {
            return;
        }
        let tone = log_tone(level, message);
        let was_hidden = self.activity_hidden || self.logs.is_empty();
        if tone == LogTone::Error {
            self.activity_error = true;
        } else if tone == LogTone::Success {
            self.activity_error = false;
        } else if self.activity_error
            && self
                .logs
                .back()
                .is_some_and(|log| log.tone == LogTone::Error)
        {
            self.activity_error = false;
        }
        self.activity_visible_until = None;
        self.activity_leaving_until = None;
        self.activity_hidden = false;
        if was_hidden {
            self.activity_anim_seq = self.activity_anim_seq.wrapping_add(1);
        }
        self.last_log = Some(message.to_string());
        self.logs.push_back(LogLine {
            message: message.to_string(),
            time: clock_time(),
            tone,
        });
        while self.logs.len() > 24 {
            self.logs.pop_front();
        }
    }

    pub fn cancel_available(&self) -> bool {
        self.wallpaper_busy
            || self.setup_running
            || self.resume_busy
            || (self.backend.is_some()
                && (self.game_job.is_some()
                    || self.checkout_busy
                    || self.tier_busy.is_some()
                    || self.incremental_busy.is_some()))
    }

    pub fn request_cancel(&mut self, cx: &mut Context<Self>) {
        if self.cancel_requested {
            return;
        }
        if self.setup_running {
            self.cancel_setup(cx);
            return;
        }
        if self.wallpaper_busy {
            self.cancel_requested = true;
            self.wallpaper_cancel.store(true, Ordering::SeqCst);
            self.push_log("launcher", "info", "正在请求取消拉取壁纸包…");
            cx.notify();
            return;
        }
        let Some(client) = self.backend.clone() else {
            return;
        };
        self.cancel_requested = true;
        self.push_log("launcher", "info", "正在请求取消当前任务…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.cancel();
            let _ = tx.send(UiMessage::Cancel(result));
        });
        cx.notify();
    }

    pub fn wave_active(&self) -> bool {
        self.wave_motion_allowed()
            && (self.progress.is_some() || self.setup_running || self.wallpaper_busy)
    }

    pub fn wave_motion_allowed(&self) -> bool {
        self.settings.wave_motion && !self.settings.reduce_motion
    }

    pub fn progress_style(&self) -> ProgressStyle {
        if self.settings.progress_style == "water" {
            ProgressStyle::WaterFill
        } else {
            ProgressStyle::MaterialLine
        }
    }

    pub fn effective_progress(&self) -> Option<ProgressView> {
        if let Some(progress) = &self.progress {
            return Some(progress.clone());
        }
        if self.resume_busy
            && let Some(pending) = &self.pending_download
        {
            let total =
                (pending.progress.total_bytes > 0).then_some(pending.progress.total_bytes as f64);
            return Some(ProgressView {
                kind: None,
                label: pending.label.clone(),
                completed: pending.progress.completed_bytes as f64,
                total,
                speed: Some(0.0),
                seq: u64::MAX,
                file: pending.progress.file.clone(),
                action: Some(pending.action.clone()),
                downloading: Some(true),
            });
        }
        self.setup_running
            .then(|| ProgressView::indeterminate("安装 Linux 运行环境"))
    }

    pub fn clear_progress(&mut self) {
        self.progress = None;
        self.progress_tasks.clear();
        self.progress_seen_overall = false;
        self.progress_seq = 0;
    }

    fn pick_progress(&self) -> Option<ProgressView> {
        if self.progress_seen_overall {
            return self
                .progress_tasks
                .values()
                .filter(|task| task.is_overall())
                .max_by_key(|task| task.seq)
                .cloned();
        }
        self.progress_tasks
            .values()
            .filter(|task| !task.is_stage_group())
            .max_by(|a, b| {
                a.total
                    .unwrap_or(-1.0)
                    .total_cmp(&b.total.unwrap_or(-1.0))
                    .then_with(|| a.seq.cmp(&b.seq))
            })
            .cloned()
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
        self.idle_secs = 0;
        self.settings.wallpaper = self.current_wallpaper_key();
        let _ = self.settings.save();
        self.ensure_current_palette();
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
        self.nav_menu_open = false;
        cx.notify();
    }

    pub fn close_modal(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::None;
        cx.notify();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        let previous = self.page;
        let animate =
            previous != page && self.settings.tab_animation && !self.settings.reduce_motion;
        self.page = page;
        self.nav_menu_open = false;
        if animate {
            self.previous_page = Some(previous);
            self.page_anim_seq += 1;
            let seq = self.page_anim_seq;
            let timeout = motion::page_timeout_ms(self.settings.tab_animation_speed);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(timeout))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.page_anim_seq == seq {
                        this.previous_page = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.previous_page = None;
        }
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

    pub fn select_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        if self.settings_tab == tab {
            return;
        }
        let previous = self.settings_tab;
        let animate = self.settings.tab_animation && !self.settings.reduce_motion;
        self.settings_tab = tab;
        if animate {
            self.previous_settings_tab = Some(previous);
            self.settings_tab_anim_seq += 1;
            let seq = self.settings_tab_anim_seq;
            let timeout = motion::page_timeout_ms(self.settings.tab_animation_speed);
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(timeout))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.settings_tab_anim_seq == seq {
                        this.previous_settings_tab = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        } else {
            self.previous_settings_tab = None;
        }
        cx.notify();
    }

    pub fn progress_title(&self, progress: &ProgressView) -> String {
        if progress.label == "Total Download" {
            if let Some(job) = &self.game_job {
                return job.clone();
            }
            if self.setup_running {
                return "正在安装 Linux 运行环境".into();
            }
            return if self
                .update_check
                .as_ref()
                .is_some_and(|check| check.game_update_release_kind == "patch")
            {
                "版本补丁下载".into()
            } else {
                "下载更新".into()
            };
        }
        progress.label.clone()
    }

    pub fn cancel_action_label(&self, progress: &ProgressView) -> &'static str {
        match progress.action.as_deref() {
            Some("resource-tier" | "checkout" | "resource") => "取消切换",
            Some("incremental-apply" | "apply") => "取消应用",
            _ if self.checkout_busy || self.tier_busy.is_some() => "取消切换",
            _ if self.incremental_busy.as_deref() == Some("apply") => "取消应用",
            _ => "取消下载",
        }
    }

    pub fn plan_is_predownload(&self) -> bool {
        if !self.update_plan.available || !self.update_plan.ready {
            return false;
        }
        if let Some(check) = &self.update_check
            && check.game_update_available
            && check.game_latest_version.as_deref()
                == Some(self.update_plan.target_version.as_str())
        {
            return match check.game_update_apply_policy.as_str() {
                APPLY_POLICY_WAIT => true,
                APPLY_POLICY_IMMEDIATE => false,
                "" => self.update_plan.predownload && check.game_update_predownload,
                _ => false,
            };
        }
        if !self.update_plan.predownload {
            return self.update_plan.apply_policy == APPLY_POLICY_WAIT;
        }
        if !self.update_plan.apply_policy.is_empty() {
            return self.update_plan.apply_policy == APPLY_POLICY_WAIT;
        }
        true
    }

    pub fn refresh_update_plan_state(&mut self) -> bool {
        let plan = self
            .effective_path()
            .map(|path| transfer::read_update_plan(&path))
            .unwrap_or_default();
        let identity = if plan.available {
            format!(
                "{}|{}|{}|{}|{}|{}",
                plan.server,
                plan.tier,
                plan.target_version,
                plan.predownload,
                plan.release_kind,
                plan.apply_policy
            )
        } else {
            String::new()
        };
        let mut dirty = false;
        if identity != self.plan_identity {
            self.plan_identity = identity;
            self.plan_dismissed = false;
            self.plan_auto_apply_attempted = false;
            dirty = true;
        }
        if plan != self.update_plan {
            self.update_plan = plan;
            dirty = true;
        }
        dirty
    }

    fn active_resume_spec(&self) -> Option<(String, String, Option<String>, Option<String>, bool)> {
        if self.resume_busy
            && let Some(pending) = &self.pending_download
        {
            return Some((
                pending.action.clone(),
                pending.label.clone(),
                pending.target.clone(),
                pending.cache_mode.clone(),
                pending.force_verify,
            ));
        }
        if let Some(action) = self.incremental_busy.as_deref()
            && matches!(action, "download" | "update")
        {
            return Some((
                "incremental-download".into(),
                "下载更新".into(),
                None,
                None,
                false,
            ));
        }
        if self.checkout_busy {
            let target = self.checkout_target.clone();
            let label = target
                .as_deref()
                .and_then(|key| {
                    self.servers
                        .iter()
                        .find(|server| server.key == key)
                        .map(|server| format!("切换到{}", server.name))
                })
                .unwrap_or_else(|| "服务器切换".into());
            return Some(("checkout".into(), label, target, None, false));
        }
        if self.game_job_kind == Some("sync") {
            return Some((
                "sync".into(),
                "校验修复与文件下载".into(),
                None,
                None,
                false,
            ));
        }
        None
    }

    fn update_checkpoint_from_progress(&mut self, progress: &ProgressView) {
        let Some((action, label, target, cache_mode, force_verify)) = self.active_resume_spec()
        else {
            return;
        };
        if matches!(
            progress.kind.as_deref(),
            Some("overall" | "stage_overall" | "stage_group")
        ) {
            if self.incremental_busy.as_deref() == Some("update") {
                self.clear_pending_if_action("incremental-download");
            }
            return;
        }
        if progress.is_processing() {
            return;
        }
        let has_transfer = progress.completed > 0.0
            || progress.total.unwrap_or(0.0) > 0.0
            || progress.speed.unwrap_or(0.0) > 0.0
            || progress.file.is_some();
        if !has_transfer {
            return;
        }
        let now = Instant::now();
        if self
            .last_checkpoint_save
            .is_some_and(|last| now.duration_since(last) < Duration::from_millis(650))
        {
            return;
        }
        self.last_checkpoint_save = Some(now);
        let total_bytes = progress.total.unwrap_or(0.0).max(0.0).round() as u64;
        let completed_bytes = progress.completed.max(0.0).round() as u64;
        let completed_bytes = completed_bytes.min(total_bytes.max(completed_bytes));
        let percent = if total_bytes > 0 {
            (completed_bytes as f64 / total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        let downloading = !progress.is_processing();
        let speed_bps = if downloading {
            progress.speed.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
        let eta_seconds = if speed_bps > 1.0 && total_bytes > completed_bytes {
            Some((total_bytes - completed_bytes) as f64 / speed_bps)
        } else {
            None
        };
        let now_ms = transfer::now_ms();
        let checkpoint = DownloadCheckpoint {
            schema: 1,
            action,
            label: label.clone(),
            target,
            cache_mode,
            force_verify,
            paused: false,
            progress: TransferProgress {
                action: String::new(),
                label,
                completed_bytes,
                total_bytes,
                speed_bps,
                percent,
                eta_seconds,
                file: progress.file.clone(),
                downloading,
                indeterminate: total_bytes == 0,
                updated_at_ms: now_ms,
            },
            saved_at_ms: now_ms,
        };
        let mut checkpoint = checkpoint;
        checkpoint.progress.action = checkpoint.action.clone();
        if transfer::save_pending(&checkpoint).is_ok() {
            self.pending_download = Some(checkpoint);
        }
    }

    fn clear_pending_download(&mut self) {
        self.pending_download = None;
        self.resume_prompt_open = false;
        let _ = transfer::discard_pending();
    }

    fn clear_pending_if_action(&mut self, action: &str) {
        if self
            .pending_download
            .as_ref()
            .is_some_and(|pending| pending.action == action)
        {
            self.clear_pending_download();
        }
    }

    fn reload_pending_download(&mut self) {
        self.pending_download = transfer::load_pending();
        self.resume_prompt_open = self.pending_download.is_some();
    }

    pub fn resume_later(&mut self, cx: &mut Context<Self>) {
        self.resume_prompt_open = false;
        cx.notify();
    }

    pub fn discard_pending_download(&mut self, cx: &mut Context<Self>) {
        if self.resume_busy {
            return;
        }
        match transfer::discard_pending() {
            Ok(()) => {
                self.pending_download = None;
                self.resume_prompt_open = false;
                self.notify_ok("已丢弃上次保存的下载进度");
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn resume_pending_download(&mut self, cx: &mut Context<Self>) {
        if self.resume_busy {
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
        let Some(pending) = self.pending_download.clone() else {
            return;
        };
        self.resume_busy = true;
        self.resume_prompt_open = false;
        self.cancel_requested = false;
        self.last_checkpoint_save = None;
        self.push_log("download", "info", "正在继续上次未完成的下载…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = match pending.action.as_str() {
                "incremental-download" => client.incremental(&path, "download", false, None, false),
                "checkout" => match pending.target.as_deref() {
                    Some(target) => client.checkout(
                        &path,
                        target,
                        pending.force_verify,
                        false,
                        pending.cache_mode.as_deref(),
                    ),
                    None => Err(BackendError::Protocol(
                        "已保存的下载进度缺少目标服务器".into(),
                    )),
                },
                "sync" => client.sync(&path, false, false, true),
                _ => Err(BackendError::Protocol(
                    "已保存的下载类型不受支持，无法继续".into(),
                )),
            };
            let _ = tx.send(UiMessage::ResumeDownload(result));
        });
        cx.notify();
    }

    pub fn install_ready_plan(&mut self, cx: &mut Context<Self>) {
        if self.incremental_busy.is_some() || self.game_job.is_some() {
            return;
        }
        if self.game_running || self.launching || self.stopping_game {
            self.notify_error("请先关闭游戏，再安装更新");
            cx.notify();
            return;
        }
        if !self.update_plan.available || !self.update_plan.ready {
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
        self.incremental_busy = Some("apply".into());
        self.cancel_requested = false;
        self.last_checkpoint_save = None;
        self.push_log("download", "info", "正在安装已下载的更新…");
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.incremental(&path, "apply", false, None, true);
            let _ = tx.send(UiMessage::Incremental {
                action: "apply".into(),
                result,
            });
        });
        cx.notify();
    }

    pub fn plan_later(&mut self, cx: &mut Context<Self>) {
        self.plan_dismissed = true;
        self.notify_ok("已稍后安装，更新内容仍保留在本机");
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

    pub fn check_updates(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            return;
        };
        if self.update_check_busy {
            return;
        }
        self.update_check_busy = true;
        self.last_update_check = Some(Instant::now());
        let path = self.effective_path();
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = client.check_updates(path.as_deref());
            let _ = tx.send(UiMessage::UpdateCheck(result));
        });
        cx.notify();
    }

    pub fn check_updates_manual(&mut self, cx: &mut Context<Self>) {
        if self.backend.is_none() {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        }
        if self.update_check_busy {
            return;
        }
        self.manual_update_check = true;
        self.check_updates(cx);
    }

    pub(crate) fn game_update_should_apply(&self) -> bool {
        let Some(check) = &self.update_check else {
            return false;
        };
        crate::ops::game_update_should_apply(check, crate::ops::unix_now())
    }

    pub(crate) fn game_update_offer(&self) -> Option<(String, String)> {
        let check = self.update_check.as_ref()?;
        if !check.game_update_available {
            return None;
        }
        let version = check
            .game_latest_version
            .clone()
            .unwrap_or_else(|| "新版本".into());
        let apply_now = self.game_update_should_apply();
        let hint = if check.game_update_cached {
            if !apply_now {
                "已合并，待维护结束"
            } else if self.update_plan.available
                && self.update_plan.ready
                && !self.plan_is_predownload()
            {
                if self.plan_auto_apply_attempted {
                    "已下载，点击重试应用"
                } else {
                    "更新已下载，准备应用"
                }
            } else {
                "已合并，点击应用"
            }
        } else if apply_now {
            "点击下载并更新"
        } else {
            "下载合并，维护后应用"
        };
        Some((version, hint.to_string()))
    }

    pub fn start_game_update(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.backend.clone() else {
            self.notify_error("ww-manager 后端未连接");
            cx.notify();
            return;
        };
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.incremental_busy.is_some() || self.game_job.is_some() {
            return;
        }
        let Some(check) = self.update_check.clone() else {
            self.check_updates(cx);
            return;
        };
        let plan = match crate::ops::game_update_plan(&check, crate::ops::unix_now()) {
            crate::ops::GameUpdateDecision::NotAvailable => return,
            crate::ops::GameUpdateDecision::Waiting => {
                self.notify_ok("更新包已合并，等待维护结束后再点击应用");
                cx.notify();
                return;
            }
            crate::ops::GameUpdateDecision::Run(plan) => plan,
        };
        self.incremental_busy = Some(plan.action().to_string());
        self.last_checkpoint_save = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let (action, result) = crate::ops::execute_game_update(&client, &path, plan);
            let _ = tx.send(UiMessage::Incremental { action, result });
        });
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
        let path = self.effective_path();
        self.setup = Some(runtime::status(&self.settings, path.as_deref()));
        self.setup_busy = false;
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
                if self.settings.skip_server_switch_confirm {
                    self.confirm_action(ConfirmAction::Checkout(target.to_string()), cx);
                } else {
                    self.confirm_remember = false;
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
        }
        cx.notify();
    }

    pub fn ask_stop_game(&mut self, cx: &mut Context<Self>) {
        if !self.game_running || self.stopping_game {
            return;
        }
        self.open_modal(
            Modal::Confirm(ConfirmDialog {
                title: "关闭游戏".into(),
                message: "将关闭鸣潮及其后台辅助进程（SDK、平台组件和运行环境服务）。未保存的游戏进度可能丢失。".into(),
                confirm_label: "关闭游戏".into(),
                danger: true,
                action: ConfirmAction::StopGame,
            }),
            cx,
        );
    }

    pub fn launch_game(&mut self, cx: &mut Context<Self>) {
        if self.launching || self.stopping_game {
            return;
        }
        if self.game_running {
            self.ask_stop_game(cx);
            return;
        }
        if self.incremental_busy.as_deref() == Some("apply") {
            self.notify_ok("正在应用更新，请稍候");
            cx.notify();
            return;
        }
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        let settings = self.settings.clone();
        let tier = crate::ops::launch_tier(self.status.as_ref(), self.resources.as_deref());
        self.launching = true;
        self.game_launch_started = Some(Instant::now());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = runtime::launch(&settings, &path, tier.as_deref());
            let _ = tx.send(UiMessage::Launch(result));
        });
        cx.notify();
    }

    pub fn start_setup(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.path_required() else {
            cx.notify();
            return;
        };
        if self.setup_running {
            return;
        }
        self.setup_running = true;
        if !matches!(self.modal, Modal::Onboarding) {
            self.modal = Modal::None;
        }
        self.setup_cancel.store(false, Ordering::SeqCst);
        self.last_log = Some("准备安装 Linux 运行环境".into());
        let tx = self.ui_tx.clone();
        let log_tx = self.ui_tx.clone();
        let settings = self.settings.clone();
        let cancel = self.setup_cancel.clone();
        thread::spawn(move || {
            let mut log = |line: String| {
                let _ = log_tx.send(UiMessage::RuntimeLog(line));
            };
            let options = SetupOptions {
                yes: true,
                cancel: Some(cancel),
                ..SetupOptions::default()
            };
            let result = runtime::setup_linux(&settings, &path, &options, &mut log);
            let _ = tx.send(UiMessage::SetupDone(result));
        });
        cx.notify();
    }

    pub fn cancel_setup(&mut self, cx: &mut Context<Self>) {
        if !self.setup_running || self.setup_cancel.swap(true, Ordering::SeqCst) {
            return;
        }
        self.push_log("runtime", "info", "正在取消安装 Linux 运行环境…");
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
        let tier_owned = tier.to_string();
        let resources = self.resources.clone();
        self.tier_busy = Some(tier_owned.clone());
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = crate::ops::install_resource(
                &client,
                &path,
                &tier_owned,
                resources.as_deref(),
                false,
                None,
                None,
            );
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
                message: "将由启动器直接下载并校验 dwproton、初始化 prefix 并配置 DXVK/VKD3D/字体。需要 curl、tar、sha512sum 等系统工具；不会自动调用 sudo 或系统包管理器。日志会显示在底部状态栏。".into(),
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

    pub fn reset_app_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let game_dir = self.settings.game_dir.clone();
        self.settings = AppSettings::default();
        self.settings.game_dir = game_dir;
        let defaults = [
            (
                self.slider_brightness.clone(),
                self.settings.background_brightness as f32,
            ),
            (
                self.slider_blur.clone(),
                self.settings.background_blur as f32,
            ),
            (
                self.slider_glass.clone(),
                self.settings.glass_opacity as f32,
            ),
            (
                self.slider_speed.clone(),
                self.settings.tab_animation_speed as f32,
            ),
        ];
        for (state, value) in defaults {
            state.update(cx, |state, cx| {
                state.set_value(SliderValue::Single(value), window, cx);
            });
        }
        self.custom_images.clear();
        self.palette_cache.clear();
        self.idle_secs = 0;
        self.paused = false;
        sync_fonts(&self.settings);
        match self.settings.save() {
            Ok(()) => self.notify_ok("已恢复默认应用设置"),
            Err(error) => self.notify_error(error),
        }
        self.rebuild_wallpaper_pool(None);
        self.refresh_setup(cx);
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

    pub fn open_meta_editor(
        &mut self,
        field: MetaField,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = field.value(&self.settings);
        self.text_input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
        self.open_modal(Modal::EditMeta(field), cx);
    }

    pub fn save_meta_edit(
        &mut self,
        field: MetaField,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = self.text_input.read(cx).value().trim().to_string();
        if field == MetaField::EnvVars
            && let Err(error) = runtime::parse_env_vars(&raw)
        {
            self.notify_error(error);
            cx.notify();
            return;
        }
        if field == MetaField::Resolution
            && let Err(error) = runtime::parse_resolution(&raw)
        {
            self.notify_error(error);
            cx.notify();
            return;
        }
        match field {
            MetaField::LaunchCommand => self.settings.launch_command = raw,
            MetaField::ProtonVersion => {
                self.settings.proton_version = if raw.is_empty() { "latest".into() } else { raw };
            }
            MetaField::ProtonDir => self.settings.proton_dir = raw,
            MetaField::PrefixPath => self.settings.prefix_path = raw,
            MetaField::EnvVars => self.settings.env_vars = raw,
            MetaField::Resolution => self.settings.resolution = raw,
            MetaField::ExtraArgs => self.settings.extra_args = raw,
        }
        match self.settings.save() {
            Ok(()) => {
                self.notify_ok(format!("已保存{}", field.title()));
                self.modal = Modal::None;
                self.refresh_setup(cx);
            }
            Err(error) => self.notify_error(error),
        }
        cx.notify();
    }

    pub fn set_setting(&mut self, cx: &mut Context<Self>, update: impl FnOnce(&mut AppSettings)) {
        update(&mut self.settings);
        match self.settings.save() {
            Ok(()) => self.refresh_setup(cx),
            Err(error) => self.notify_error(error),
        }
        cx.notify();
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
            .map(|(key, _)| (*key).to_string())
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
            "sync",
            move |client, path| client.sync(&path, false, new_version, recheck),
            cx,
        );
    }

    fn start_game_job(
        &mut self,
        label: String,
        kind: &'static str,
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
        self.game_job_kind = Some(kind);
        self.last_checkpoint_save = None;
        let tx = self.ui_tx.clone();
        thread::spawn(move || {
            let result = job(client, path);
            let _ = tx.send(UiMessage::GameJob { label, result });
        });
        cx.notify();
    }

    pub fn reconnect_backend(&mut self, cx: &mut Context<Self>) {
        self.backend = None;
        self.status = None;
        self.config = None;
        self.resources = None;
        self.clean_categories = None;
        self.update_check = None;
        self.update_check_busy = false;
        self.manual_update_check = false;
        self.last_update_check = None;
        self.selected_clean.clear();
        self.clear_progress();
        self.backend_error = None;
        match BackendClient::spawn(BackendConfig::default()) {
            Ok(client) => {
                self.backend = Some(client);
                self.notify_ok("ww-manager 已重新连接");
                self.refresh_status(cx);
                self.refresh_config(cx);
                self.refresh_setup(cx);
                self.check_updates(cx);
                match self.page {
                    Page::Install => {
                        self.refresh_resources(cx);
                    }
                    Page::Clean if self.effective_path().is_some() => self.refresh_clean(cx),
                    _ => {}
                }
            }
            Err(error) => {
                let message = format!("重新连接 ww-manager 失败：{error}");
                self.backend_error = Some(error.to_string());
                self.push_log("ww-manager", "error", message.clone());
                self.notify_error(message);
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
                    let result = crate::ops::delete_clean_targets(&client, &path, &targets);
                    let _ = tx.send(UiMessage::CleanDone(result));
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
                if self.confirm_remember && !self.settings.skip_server_switch_confirm {
                    self.settings.skip_server_switch_confirm = true;
                    if let Err(error) = self.settings.save() {
                        self.notify_error(error);
                    }
                }
                self.modal = Modal::None;
                self.checkout_busy = true;
                self.checkout_target = Some(server.clone());
                self.last_checkpoint_save = None;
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
                    "download",
                    move |client, path| client.download(&path, &server, &tier, false),
                    cx,
                );
            }
            ConfirmAction::StopGame => {
                let Some(path) = self.path_required() else {
                    self.modal = Modal::None;
                    cx.notify();
                    return;
                };
                if self.stopping_game {
                    return;
                }
                self.modal = Modal::None;
                self.stopping_game = true;
                let settings = self.settings.clone();
                let tx = self.ui_tx.clone();
                thread::spawn(move || {
                    let result = runtime::stop_game(&path, &settings);
                    let _ = tx.send(UiMessage::GameStop(result));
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
                        Ok(mut status) => {
                            if let Some(check) = &self.update_check {
                                if check.tool_update_available {
                                    status.update_available = true;
                                }
                                if check.latest_tool_version.is_some() {
                                    status.latest_tool_version = check.latest_tool_version.clone();
                                }
                                if status.tool_version.is_none() {
                                    status.tool_version = check.tool_version.clone();
                                }
                            }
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
                            self.refresh_setup(cx);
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
            UiMessage::RuntimeLog(line) => {
                self.push_log("runtime", "info", line);
            }
            UiMessage::GameLog(line) => {
                if !game_log_is_noise(&line) {
                    self.push_log("game", "info", line);
                }
            }
            UiMessage::Cancel(result) => match result {
                Ok(value) => {
                    let cancelled = value
                        .get("cancelled")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if cancelled {
                        self.push_log("launcher", "info", "已请求取消，等待后端停止任务…");
                    } else {
                        self.cancel_requested = false;
                        self.push_log("launcher", "info", "当前没有正在执行的可取消任务");
                    }
                }
                Err(error) => {
                    self.cancel_requested = false;
                    self.push_log("launcher", "error", format!("取消失败：{error}"));
                }
            },
            UiMessage::SetupDone(result) => {
                self.setup_running = false;
                self.setup_cancel.store(false, Ordering::SeqCst);
                self.clear_progress();
                match result {
                    Ok(outcome) => {
                        if let Some(version) = &outcome.proton_version {
                            let proton_dir = outcome
                                .proton_dir
                                .as_ref()
                                .map(|path| path.display().to_string())
                                .unwrap_or_default();
                            self.last_log = Some(format!(
                                "dwproton {version} 已就绪：{proton_dir} · prefix {}",
                                outcome.prefix_dir.display()
                            ));
                        }
                        self.notify_ok("Linux 运行环境安装完成");
                    }
                    Err(error) if error == "已取消" => {
                        self.last_log = Some("已取消安装 Linux 运行环境".into());
                        self.push_log("runtime", "warning", "已取消安装 Linux 运行环境");
                    }
                    Err(error) => {
                        self.last_log = Some(error.clone());
                        self.notify_error(error);
                    }
                }
                self.refresh_setup(cx);
                self.refresh_config(cx);
                self.refresh_status(cx);
                self.refresh_resources(cx);
            }
            UiMessage::Launch(result) => match result {
                Ok(info) => {
                    self.launching = true;
                    self.game_launch_started = Some(Instant::now());
                    self.push_log(
                        "launcher",
                        "info",
                        format!(
                            "游戏已启动（PID {}，{}：{}，档位 {}，目录 {}，日志 {}）",
                            info.pid,
                            info.mode,
                            info.program,
                            info.tier.as_deref().unwrap_or("未设置"),
                            info.game_dir.display(),
                            info.log_path.display()
                        ),
                    );
                    spawn_game_log_tail(info.log_path.clone(), info.pid, self.ui_tx.clone());
                    self.notify_ok("正在启动游戏");
                }
                Err(error) => {
                    self.launching = false;
                    self.game_launch_started = None;
                    self.push_log("launcher", "error", error.clone());
                    self.notify_error(error);
                }
            },
            UiMessage::GameStop(result) => {
                self.stopping_game = false;
                match result {
                    Ok(count) => {
                        self.game_running = false;
                        self.launching = false;
                        self.game_launch_started = None;
                        self.push_log("launcher", "info", format!("已关闭游戏进程（{count} 个）"));
                        self.notify_ok(format!("已关闭游戏进程（{count} 个）"));
                    }
                    Err(error) => {
                        self.push_log("launcher", "error", error.clone());
                        self.notify_error(error);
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
            UiMessage::UpdateCheck(result) => {
                self.update_check_busy = false;
                let manual = std::mem::take(&mut self.manual_update_check);
                let mut feedback: Option<(bool, String)> = None;
                match result {
                    Ok(value) => match UpdateCheck::from_value(&value) {
                        Ok(check) => {
                            if let Some(status) = self.status.as_mut() {
                                if let Some(version) = &check.tool_version {
                                    status.tool_version = Some(version.clone());
                                }
                                if let Some(version) = &check.latest_tool_version {
                                    status.latest_tool_version = Some(version.clone());
                                }
                                status.update_available = check.tool_update_available;
                            }
                            if check.game_update_available {
                                if let Some(version) = &check.game_latest_version {
                                    self.push_log(
                                        "ww-manager",
                                        "info",
                                        format!("检测到游戏更新版本 {version}"),
                                    );
                                }
                            }
                            if manual {
                                feedback = Some(if check.game_update_available {
                                    (
                                        true,
                                        format!(
                                            "发现游戏新版本 {}",
                                            check
                                                .game_latest_version
                                                .as_deref()
                                                .unwrap_or("新版本")
                                        ),
                                    )
                                } else if check.tool_update_available {
                                    (
                                        true,
                                        format!(
                                            "ww-manager 可更新至 {}",
                                            check
                                                .latest_tool_version
                                                .as_deref()
                                                .unwrap_or("新版本")
                                        ),
                                    )
                                } else {
                                    (true, "已是最新版本".to_string())
                                });
                            }
                            self.update_check = Some(check);
                        }
                        Err(error) => {
                            self.push_log(
                                "ww-manager",
                                "warning",
                                format!("更新检查响应异常：{error}"),
                            );
                            if manual {
                                feedback = Some((false, format!("检查更新失败：{error}")));
                            }
                        }
                    },
                    Err(error) => {
                        self.push_log(
                            "ww-manager",
                            "warning",
                            format!("检查更新失败：{}", friendly_error(&error)),
                        );
                        if manual {
                            feedback =
                                Some((false, format!("检查更新失败：{}", friendly_error(&error))));
                        }
                    }
                }
                if let Some((ok, message)) = feedback {
                    if ok {
                        self.notify_ok(message);
                    } else {
                        self.notify_error(message);
                    }
                }
            }
            UiMessage::TierAction { tier, result } => {
                self.tier_busy = None;
                self.cancel_requested = false;
                match result {
                    Ok(_) => self.notify_ok(format!("{tier} 画质包操作完成")),
                    Err(error) => self.notify_error_from(&error),
                }
                self.clear_progress();
                self.refresh_resources(cx);
                self.refresh_status(cx);
            }
            UiMessage::Checkout(result) => {
                self.checkout_busy = false;
                self.checkout_target = None;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        self.clear_pending_if_action("checkout");
                        self.push_log("launcher", "success", "服务器切换操作完成");
                        self.notify_ok("服务器切换操作完成");
                    }
                    Err(error) => {
                        self.reload_pending_download();
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("服务器切换失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::GameJob { label, result } => {
                self.game_job = None;
                let kind = self.game_job_kind.take();
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        if kind == Some("sync") {
                            self.clear_pending_if_action("sync");
                        }
                        self.push_log("launcher", "success", format!("{label}完成"));
                        self.notify_ok(format!("{label}完成"));
                    }
                    Err(error) => {
                        if kind == Some("sync") {
                            self.reload_pending_download();
                        }
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("{label}失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_setup(cx);
                self.refresh_resources(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::Incremental { action, result } => {
                self.incremental_busy = None;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                let applied = action == "apply" || action == "update";
                let resumable = action == "download" || action == "update";
                match result {
                    Ok(_) => {
                        if resumable {
                            self.clear_pending_if_action("incremental-download");
                        }
                        if let Some(check) = self.update_check.as_mut() {
                            if applied {
                                check.game_update_available = false;
                                check.game_update_cached = false;
                            } else if action == "download" {
                                check.game_update_cached = true;
                            }
                        }
                        let release_kind = self
                            .update_check
                            .as_ref()
                            .map(|check| check.game_update_release_kind.as_str())
                            .unwrap_or_default();
                        let predownload = self.update_check.as_ref().is_some_and(|check| {
                            check.game_update_predownload
                                && check.game_update_release_kind != "patch"
                        });
                        let message = if action == "update" {
                            "游戏更新完成".to_string()
                        } else if applied {
                            "更新已应用".to_string()
                        } else if release_kind == "patch" {
                            "版本补丁下载完成".to_string()
                        } else if predownload {
                            "更新预下载完成".to_string()
                        } else {
                            "更新下载完成".to_string()
                        };
                        self.push_log("ww-manager", "success", message.clone());
                        self.notify_ok(message);
                    }
                    Err(error) => {
                        let download_complete =
                            self.pending_download.as_ref().is_some_and(|pending| {
                                pending.progress.total_bytes > 0
                                    && pending.progress.completed_bytes
                                        >= pending.progress.total_bytes
                            });
                        if action == "update" && download_complete {
                            self.clear_pending_if_action("incremental-download");
                        } else if resumable {
                            self.reload_pending_download();
                        }
                        let label = if applied {
                            "应用更新失败"
                        } else {
                            "下载更新失败"
                        };
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("{label}：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_resources(cx);
                self.check_updates(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::ResumeDownload(result) => {
                self.resume_busy = false;
                self.cancel_requested = false;
                self.last_checkpoint_save = None;
                self.clear_progress();
                match result {
                    Ok(_) => {
                        self.clear_pending_download();
                        self.push_log("launcher", "success", "上次未完成的下载已完成");
                        self.notify_ok("上次未完成的下载已完成");
                    }
                    Err(error) => {
                        self.reload_pending_download();
                        self.push_log(
                            "ww-manager",
                            "error",
                            format!("继续下载失败：{}", friendly_error(&error)),
                        );
                        self.notify_error_from(&error);
                    }
                }
                self.refresh_status(cx);
                self.refresh_resources(cx);
                self.check_updates(cx);
                self.refresh_update_plan_state();
            }
            UiMessage::ToolUpdateLog { level, message } => {
                self.push_log("ww-manager", level, message);
                cx.notify();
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
            UiMessage::WallpaperProgress(progress) => {
                self.wallpaper_progress = Some(progress);
            }
            UiMessage::WallpaperLog { level, message } => {
                self.push_log("wallpaper", level, message);
            }
            UiMessage::WallpaperFetch(result) => {
                self.wallpaper_busy = false;
                self.wallpaper_progress = None;
                self.cancel_requested = false;
                match result {
                    Ok(status) => {
                        self.wallpaper_pack = status;
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        self.notify_ok(format!(
                            "壁纸包已就绪（{}/{}）",
                            self.wallpaper_pack.installed_count, self.wallpaper_pack.total_count
                        ));
                    }
                    Err(error) => {
                        self.wallpaper_pack = wallpaper::status();
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        if error == "已取消" {
                            self.notify_ok("已取消拉取官方壁纸包");
                        } else {
                            self.notify_error(format!("拉取壁纸失败：{error}"));
                        }
                    }
                }
            }
            UiMessage::WallpaperRemoved(result) => {
                self.wallpaper_busy = false;
                self.wallpaper_progress = None;
                self.cancel_requested = false;
                match result {
                    Ok(status) => {
                        self.wallpaper_pack = status;
                        let key = self.current_wallpaper_key();
                        self.rebuild_wallpaper_pool(key.as_deref());
                        self.notify_ok("已删除已下载的壁纸包");
                    }
                    Err(error) => self.notify_error(format!("删除壁纸失败：{error}")),
                }
            }
            UiMessage::WallpaperPicked { kind, result } => {
                self.wallpaper_pick_busy = false;
                match result {
                    Ok(Some(path)) => {
                        let raw = path.to_string_lossy().into_owned();
                        if let Err(error) = self.apply_custom_wallpaper(&kind, &raw, cx) {
                            self.notify_error(error);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.notify_error(format!(
                            "无法打开系统文件选择器：{error}，可改用「手动输入路径」"
                        ));
                    }
                }
            }
            UiMessage::OnboardingBackendLog { level, message } => {
                self.onboarding.note = message.clone();
                self.push_log("backend-install", level, message);
                cx.notify();
            }
            UiMessage::OnboardingBackendDone(result) => {
                self.backend_install_running = false;
                self.backend_install_cancel.store(false, Ordering::SeqCst);
                match result {
                    Ok(version) => {
                        self.onboarding.error = None;
                        self.onboarding.note = format!("ww-manager 已安装：{version}");
                        self.reconnect_backend(cx);
                    }
                    Err(error) if error == "已取消" => {
                        self.onboarding.error = None;
                        self.onboarding.note = "已取消安装 ww-manager".into();
                    }
                    Err(error) => {
                        self.onboarding.note = "安装 ww-manager 失败".into();
                        self.onboarding.error = Some(error.clone());
                        self.notify_error(error);
                    }
                }
                cx.notify();
            }
            UiMessage::OnboardingDirPicked(result) => {
                self.onboarding_pick_busy = false;
                match result {
                    Ok(Some(path)) => {
                        self.onboarding.picked_dir = Some(path.to_string_lossy().into_owned());
                        self.onboarding.use_picked = true;
                        self.onboarding.error = None;
                    }
                    Ok(None) => {}
                    Err(error) => {
                        self.onboarding.error =
                            Some(format!("无法打开目录选择器：{error}，可改用手动输入路径"));
                    }
                }
                cx.notify();
            }
            UiMessage::LauncherUpdate(result) => {
                self.launcher_update_busy = false;
                self.launcher_update = Some(match result {
                    Ok(tag) => {
                        if crate::about::is_newer_version(&tag, env!("CARGO_PKG_VERSION")) {
                            LauncherUpdateInfo::Available(tag)
                        } else {
                            LauncherUpdateInfo::UpToDate(tag)
                        }
                    }
                    Err(error) => LauncherUpdateInfo::Failed(error),
                });
                cx.notify();
            }
        }
    }

    pub fn apply_backend_event(&mut self, event: BackendEvent) {
        match event {
            BackendEvent::Ready { .. } => {}
            BackendEvent::Log { level, message, .. } => {
                self.push_log("ww-manager", &level, message);
            }
            BackendEvent::Progress {
                task_id,
                kind,
                label,
                completed,
                total,
                speed,
                state,
                file,
                action,
                downloading,
                ..
            } => {
                let detail = !matches!(
                    kind.as_deref(),
                    Some("download_overall" | "stage_overall" | "overall" | "stage_group")
                );
                if detail && state == "added" {
                    self.push_log("download", "info", format!("开始下载：{label}"));
                } else if detail && state == "removed" {
                    self.push_log("download", "info", format!("下载结束：{label}"));
                }
                if state == "removed" {
                    self.progress_tasks.remove(&task_id);
                } else {
                    self.progress_seq += 1;
                    let view = ProgressView {
                        kind,
                        label,
                        completed,
                        total,
                        speed,
                        seq: self.progress_seq,
                        file,
                        action,
                        downloading,
                    };
                    if view.is_overall() {
                        self.progress_seen_overall = true;
                    }
                    self.progress_tasks.insert(task_id, view);
                }
                self.progress = self.pick_progress();
                if let Some(progress) = self.progress.clone() {
                    self.update_checkpoint_from_progress(&progress);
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
                self.checkout_busy = false;
                self.checkout_target = None;
                self.game_job = None;
                self.game_job_kind = None;
                self.incremental_busy = None;
                self.resume_busy = false;
                self.tool_updating = false;
                self.update_check = None;
                self.update_check_busy = false;
                self.manual_update_check = false;
                self.last_update_check = None;
                self.tier_busy = None;
                self.status = None;
                self.clear_progress();
                self.cancel_requested = false;
                self.push_log(
                    "ww-manager",
                    "error",
                    format!("与 ww-manager 的连接已断开：{message}"),
                );
                self.notify_error(format!("与 ww-manager 的连接已断开：{message}"));
            }
            BackendEvent::ProtocolError { message, .. } => {
                self.push_log("ww-manager", "warning", format!("协议警告：{message}"));
            }
        }
    }
}

fn local_utc_offset_seconds() -> i64 {
    static OFFSET: OnceLock<i64> = OnceLock::new();
    *OFFSET.get_or_init(|| {
        std::process::Command::new("date")
            .arg("+%z")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .and_then(|raw| parse_utc_offset(raw.trim()))
            .unwrap_or(0)
    })
}

fn parse_utc_offset(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() < 5 {
        return None;
    }
    let sign = match bytes[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let hours: i64 = raw.get(1..3)?.parse().ok()?;
    let minutes: i64 = raw.get(3..5)?.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3_600 + minutes * 60))
}

fn clock_time() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let seconds_of_day = (seconds + local_utc_offset_seconds()).rem_euclid(86_400) as u64;
    let hours = seconds_of_day / 3_600;
    let minutes = (seconds_of_day % 3_600) / 60;
    let secs = seconds_of_day % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

fn is_processing_label(label: &str) -> bool {
    let label = label.trim();
    if label.ends_with("...") {
        return true;
    }
    [
        "校验",
        "复核",
        "预检",
        "修复文件",
        "迁移",
        "应用差分",
        "应用增量包",
        "探测目标服差异",
        "预合并补丁",
    ]
    .iter()
    .any(|prefix| label.starts_with(prefix))
        || [
            "Verifying",
            "Re-checking",
            "Rechecking",
            "Pre-check",
            "Pre-checking",
            "Repair files",
            "Repairing",
            "Migrating",
            "Applying",
            "Probing",
            "Processing diff",
            "Pre-merging",
        ]
        .iter()
        .any(|prefix| label.starts_with(prefix))
}

fn log_tone(level: &str, message: &str) -> LogTone {
    let trimmed = message.trim_start();
    if level.eq_ignore_ascii_case("error")
        || level.eq_ignore_ascii_case("fatal")
        || trimmed.starts_with("[错误]")
        || trimmed.starts_with("[失败]")
    {
        return LogTone::Error;
    }
    if level.eq_ignore_ascii_case("warning")
        || level.eq_ignore_ascii_case("warn")
        || trimmed.starts_with("[提示]")
    {
        return LogTone::Warn;
    }
    if level.eq_ignore_ascii_case("success")
        || trimmed.starts_with("[完成]")
        || trimmed.starts_with("[✓")
        || trimmed.starts_with("✓")
    {
        return LogTone::Success;
    }
    if level.eq_ignore_ascii_case("command")
        || trimmed.starts_with('>')
        || trimmed.contains("> ww ")
    {
        return LogTone::Command;
    }
    if trimmed.contains("已完成")
        || trimmed.contains("已启动")
        || trimmed.contains("已就绪")
        || trimmed.contains("已关闭")
    {
        return LogTone::Success;
    }
    LogTone::Default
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

fn game_log_is_noise(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.contains('\u{FFFD}') || trimmed.starts_with("fixme:") {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("logwindows: error:") {
        return lower.contains("[callstack]")
            || lower.contains("can't get jsstacktrace")
            || lower.contains("can't get csharpstacktrace")
            || trimmed == "LogWindows: Error:";
    }
    if lower.starts_with("logd3d12rhi: error:") || lower.starts_with("logpakfile: error:") {
        return false;
    }
    if lower.starts_with("logkuropak: error:") {
        return !lower.contains("mounted failed");
    }
    const SIGNALS: [&str; 8] = [
        "wine: unimplemented function",
        "wine: call from",
        "unhandled exception",
        "native crash reporting",
        "fatal error!",
        "assertion failed",
        "out of memory",
        "backtrace:",
    ];
    !SIGNALS.iter().any(|signal| lower.contains(signal))
}

fn game_log_key(line: &str) -> String {
    line.chars()
        .filter(|character| character.is_alphabetic())
        .flat_map(char::to_lowercase)
        .take(160)
        .collect()
}

fn spawn_game_log_tail(path: PathBuf, pid: u32, tx: Sender<UiMessage>) {
    thread::spawn(move || {
        let mut seen = HashSet::new();
        let mut offset = fs::metadata(&path)
            .map(|meta| meta.len().saturating_sub(16 * 1024))
            .unwrap_or(0);
        let mut dead_since: Option<Instant> = None;
        let mut carry = String::new();
        let deadline = Instant::now() + Duration::from_secs(30 * 60);
        loop {
            if let Ok(mut file) = fs::File::open(&path) {
                let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
                if len > offset {
                    if file.seek(SeekFrom::Start(offset)).is_ok() {
                        let mut buffer = Vec::new();
                        if file.read_to_end(&mut buffer).is_ok() {
                            offset += buffer.len() as u64;
                            carry.push_str(&String::from_utf8_lossy(&buffer));
                            while let Some(position) = carry.find('\n') {
                                let line = carry[..position].trim_end_matches('\r').to_string();
                                carry.drain(..=position);
                                if !line.trim().is_empty()
                                    && !game_log_is_noise(&line)
                                    && seen.insert(game_log_key(&line))
                                    && tx.send(UiMessage::GameLog(line)).is_err()
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            let alive = Path::new("/proc").join(pid.to_string()).exists();
            if alive {
                dead_since = None;
            } else {
                let since = *dead_since.get_or_insert_with(Instant::now);
                if since.elapsed() > Duration::from_secs(1) {
                    break;
                }
            }
            if Instant::now() > deadline {
                break;
            }
            thread::sleep(Duration::from_millis(250));
        }
    });
}

fn manifest_asset_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets")
}

fn asset_root_for_exe(exe: &Path, manifest_root: &Path) -> PathBuf {
    if let Some(prefix) = exe.parent().and_then(Path::parent) {
        let installed = prefix.join("share/ww-launcher/assets");
        if installed.is_dir() {
            return installed;
        }
    }
    if manifest_root.is_dir() {
        return manifest_root.to_path_buf();
    }
    exe.parent()
        .and_then(Path::parent)
        .map(|prefix| prefix.join("share/ww-launcher/assets"))
        .unwrap_or_else(|| manifest_root.to_path_buf())
}

pub fn asset(relative: &str) -> PathBuf {
    let manifest = manifest_asset_root();
    let root = std::env::current_exe()
        .map(|exe| asset_root_for_exe(&exe, &manifest))
        .unwrap_or_else(|_| manifest.clone());
    root.join(relative)
}

#[cfg(test)]
mod asset_tests {
    use super::*;

    #[test]
    fn prefers_installed_assets_next_to_prefix() {
        let dir = std::env::temp_dir().join(format!(
            "ww-launcher-assets-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let exe = dir.join("usr/bin/ww-launcher");
        let installed = dir.join("usr/share/ww-launcher/assets");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::create_dir_all(installed.join("wallpapers")).unwrap();
        fs::write(installed.join("wallpapers/night.png"), b"png").unwrap();
        assert_eq!(asset_root_for_exe(&exe, &manifest_asset_root()), installed);
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod processing_label_tests {
    use super::*;

    fn progress(kind: Option<&str>, label: &str) -> ProgressView {
        ProgressView {
            kind: kind.map(ToString::to_string),
            label: label.to_string(),
            completed: 0.0,
            total: None,
            speed: None,
            seq: 0,
            file: None,
            action: None,
            downloading: None,
        }
    }

    #[test]
    fn verify_progress_is_processing_in_zh_and_en() {
        assert!(progress(None, "校验游戏文件...").is_processing());
        assert!(progress(None, "复核下载文件...").is_processing());
        assert!(progress(None, "Verifying game files...").is_processing());
        assert!(progress(None, "Re-checking downloaded files...").is_processing());
        assert!(progress(None, "Pre-check incremental files...").is_processing());
        assert!(progress(None, "Verifying local files...").is_processing());
    }

    #[test]
    fn download_and_protocol_flags_keep_priority() {
        assert!(!progress(Some("download_overall"), "Total Download").is_processing());
        assert!(!progress(None, "Total Download").is_processing());
        assert!(!progress(None, "fg_common.pak").is_processing());
        let mut flagged = progress(None, "Verifying game files...");
        flagged.downloading = Some(true);
        assert!(!flagged.is_processing());
        let mut processing = progress(None, "fg_common.pak");
        processing.downloading = Some(false);
        assert!(processing.is_processing());
    }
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
