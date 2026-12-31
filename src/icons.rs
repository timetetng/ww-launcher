use gpui_kit::prelude::*;
use gpui_kit::{Hsla, Svg, px, svg};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    Star,
    Orbit,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Pause,
    Play,
    Refresh,
    Close,
    Minus,
    ToolSliders,
    Menu,
    Moon,
    Home,
    Settings,
    Check,
    Trash,
    Folder,
    Terminal,
    HardDrive,
    Package,
    Info,
    Warning,
    Download,
    Github,
    LoaderCircle,
    Gauge,
    Timer,
    History,
}

impl AppIcon {
    fn bytes(self) -> &'static [u8] {
        match self {
            AppIcon::Star => include_bytes!("../assets/icons/star.svg"),
            AppIcon::Orbit => include_bytes!("../assets/icons/orbit.svg"),
            AppIcon::ChevronLeft => include_bytes!("../assets/icons/chevron-left.svg"),
            AppIcon::ChevronRight => include_bytes!("../assets/icons/chevron-right.svg"),
            AppIcon::ChevronDown => include_bytes!("../assets/icons/chevron-down.svg"),
            AppIcon::Pause => include_bytes!("../assets/icons/pause.svg"),
            AppIcon::Play => include_bytes!("../assets/icons/play.svg"),
            AppIcon::Refresh => include_bytes!("../assets/icons/refresh.svg"),
            AppIcon::Close => include_bytes!("../assets/icons/close.svg"),
            AppIcon::Minus => include_bytes!("../assets/icons/minus.svg"),
            AppIcon::ToolSliders => include_bytes!("../assets/icons/tool-sliders.svg"),
            AppIcon::Menu => include_bytes!("../assets/icons/menu.svg"),
            AppIcon::Moon => include_bytes!("../assets/icons/moon.svg"),
            AppIcon::Home => include_bytes!("../assets/icons/home.svg"),
            AppIcon::Settings => include_bytes!("../assets/icons/settings.svg"),
            AppIcon::Check => include_bytes!("../assets/icons/check.svg"),
            AppIcon::Trash => include_bytes!("../assets/icons/trash.svg"),
            AppIcon::Folder => include_bytes!("../assets/icons/folder.svg"),
            AppIcon::Terminal => include_bytes!("../assets/icons/terminal.svg"),
            AppIcon::HardDrive => include_bytes!("../assets/icons/hard-drive.svg"),
            AppIcon::Package => include_bytes!("../assets/icons/package.svg"),
            AppIcon::Info => include_bytes!("../assets/icons/info.svg"),
            AppIcon::Warning => include_bytes!("../assets/icons/warning.svg"),
            AppIcon::Download => include_bytes!("../assets/icons/download.svg"),
            AppIcon::Github => include_bytes!("../assets/icons/github.svg"),
            AppIcon::LoaderCircle => include_bytes!("../assets/icons/loader-circle.svg"),
            AppIcon::Gauge => include_bytes!("../assets/icons/gauge.svg"),
            AppIcon::Timer => include_bytes!("../assets/icons/timer.svg"),
            AppIcon::History => include_bytes!("../assets/icons/history.svg"),
        }
    }
}

pub fn icon(kind: AppIcon, size: f32, color: Hsla) -> Svg {
    svg().data(kind.bytes()).size(px(size)).text_color(color)
}
