use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::time::Instant;

use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::{Entity, Hsla};
use serde_json::Value;
use ww_launcher::backend::{BackendClient, BackendError};
use ww_launcher::gacha::service::{ImportOutcome, SyncOutcome};

use crate::home::{StatsSnapshot, StatsTab};
use crate::logging::LogTone;
use crate::model::{
    AppSettings, CleanCategory, ConfigSnapshot, LogLookup, RealStatus, ResourceTier, UpdateCheck,
};
use crate::onboarding_state::OnboardingState;
use crate::progress::ProgressView;
use crate::runtime;
use crate::theme::Palette;
use crate::transfer::{DownloadCheckpoint, UpdatePlan};
use crate::wallpaper::{CustomImage, WallpaperPackStatus, WallpaperProgress};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Install,
    Clean,
    Stats,
    Settings,
}

impl Page {
    pub fn uses_wallpaper_blur(self) -> bool {
        !matches!(self, Self::Home | Self::Stats)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Appearance,
    Runtime,
    Kurobbs,
    Maintenance,
    Config,
    About,
}

pub struct KurobbsLoginState {
    pub config: Option<ww_launcher::kurobbs::config::KurobbsConfig>,
    pub config_error: Option<String>,
    pub accounts: Vec<ww_launcher::kurobbs::model::GameRole>,
    pub accounts_busy: bool,
    pub accounts_seq: u64,
    pub accounts_error: Option<String>,
    pub web_busy: bool,
    pub web_url: Option<String>,
    pub web_seq: u64,
    pub web_cancel: Arc<AtomicBool>,
    pub token_save_busy: bool,
}

impl Default for KurobbsLoginState {
    fn default() -> Self {
        Self {
            config: None,
            config_error: None,
            accounts: Vec::new(),
            accounts_busy: false,
            accounts_seq: 0,
            accounts_error: None,
            web_busy: false,
            web_url: None,
            web_seq: 0,
            web_cancel: Arc::new(AtomicBool::new(false)),
            token_save_busy: false,
        }
    }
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

#[derive(Clone)]
pub struct LogLine {
    pub message: String,
    pub time: String,
    pub tone: LogTone,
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
    KurobbsLogout,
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
        if cfg!(windows) {
            match self {
                Self::LaunchCommand => {
                    "留空时使用游戏原生程序启动；填写后改为执行该命令（由 cmd /C 解析）。"
                }
                Self::ProtonVersion | Self::ProtonDir | Self::PrefixPath => {
                    "Windows 原生启动不使用此项，保留该配置不影响启动。"
                }
                Self::EnvVars => "KEY=VALUE，可用换行或分号分隔多条；在启动游戏时注入。",
                Self::Resolution => "留空由游戏决定，或填写例如 1920x1080。",
                Self::ExtraArgs => {
                    "按 shell 规则拆分后追加给游戏可执行文件，例如 -windowed -dx12。"
                }
            }
        } else {
            match self {
                Self::LaunchCommand => {
                    "留空时使用内建 dwproton 启动；填写后改为执行该命令（由 /bin/sh -c 解析）。"
                }
                Self::ProtonVersion => "填写具体 dwproton 版本号，或填写 latest 使用最新版本。",
                Self::ProtonDir => "可选：直接指定已解压的 dwproton 目录，留空时自动检测与下载。",
                Self::PrefixPath => "可选：Wine prefix 目录，留空时使用 $WW_LINUX_HOME/prefix。",
                Self::EnvVars => "KEY=VALUE，可用换行或分号分隔多条；在启动游戏时注入。",
                Self::Resolution => "留空由游戏决定，或填写例如 1920x1080。",
                Self::ExtraArgs => {
                    "按 shell 规则拆分后追加给游戏可执行文件，例如 -windowed -dx12。"
                }
            }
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
    GachaUrl,
    Stamina,
    Onboarding,
    KurobbsAccountMenu,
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
    Stats(StatsSnapshot),
    KurobbsSync {
        manual: bool,
        result: Result<(), String>,
    },
    IconsProgress {
        done: usize,
        total: usize,
    },
    IconsSynced(crate::ui_assets::IconSyncOutcome),
    KurobbsSignIn {
        manual: bool,
        result: Result<(), String>,
    },
    KurobbsAccounts {
        seq: u64,
        result: Result<(String, Vec<ww_launcher::kurobbs::model::GameRole>), String>,
    },
    KurobbsLoginReady {
        seq: u64,
        url: String,
    },
    KurobbsLoginDone {
        seq: u64,
        result: Result<String, String>,
    },
    KurobbsTokenValidated {
        token: String,
        result: Result<(), String>,
    },
    GachaSync {
        manual: bool,
        result: Result<Option<SyncOutcome>, String>,
    },
    GachaImport(Result<Option<ImportOutcome>, String>),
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
    pub stats: Option<StatsSnapshot>,
    pub stats_tab: StatsTab,
    pub stats_abyss_difficulty: String,
    pub stats_abyss_open: bool,
    pub stats_icons_busy: bool,
    pub icons_full_busy: bool,
    pub icons_progress: Option<crate::ui_assets::IconProgress>,
    pub icons_summary: Option<crate::ui_assets::IconCacheSummary>,
    pub icons_result: Option<String>,
    pub stats_busy: bool,
    pub stats_reload_pending: bool,
    pub stats_sync_busy: bool,
    pub stats_sign_in_busy: bool,
    pub last_kurobbs_sync_attempt: Option<Instant>,
    pub pending_kurobbs_auto_sync: bool,
    pub kurobbs_login: KurobbsLoginState,
    pub kurobbs_token_input: Entity<InputState>,
    pub gacha_sync_busy: bool,
    pub gacha_pick_busy: bool,
    pub gacha_message: Option<(bool, String)>,
    pub last_gacha_auto_sync: Option<Instant>,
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

#[cfg(test)]
mod tests {
    use super::Page;

    #[test]
    fn wallpaper_blur_only_applies_to_non_home_pages() {
        assert!(!Page::Home.uses_wallpaper_blur());
        assert!(!Page::Stats.uses_wallpaper_blur());
        assert!(Page::Install.uses_wallpaper_blur());
        assert!(Page::Clean.uses_wallpaper_blur());
        assert!(Page::Settings.uses_wallpaper_blur());
    }
}
