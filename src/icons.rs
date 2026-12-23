use gpui_kit::prelude::*;
use gpui_kit::{Hsla, Svg, px, svg};

#[derive(Clone, Copy)]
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
    ArrowUpRight,
    ToolSliders,
    Moon,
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
            AppIcon::ArrowUpRight => include_bytes!("../assets/icons/arrow-up-right.svg"),
            AppIcon::ToolSliders => include_bytes!("../assets/icons/tool-sliders.svg"),
            AppIcon::Moon => include_bytes!("../assets/icons/moon.svg"),
        }
    }
}

pub fn icon(kind: AppIcon, size: f32, color: Hsla) -> Svg {
    svg().data(kind.bytes()).size(px(size)).text_color(color)
}
