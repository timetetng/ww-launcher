#![allow(dead_code)]
//! 战绩页面使用的随仓字体加载。

use std::borrow::Cow;

pub const SERIF: &str = "Noto Serif SC";
pub const NUM: &str = "Oswald";
pub const MONO: &str = "JetBrains Mono";

const SERIF_BLACK: &[u8] = include_bytes!("../assets/fonts/NotoSerifSC-Black.otf");
const OSWALD_BOLD: &[u8] = include_bytes!("../assets/fonts/Oswald-Bold.ttf");
const OSWALD_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Oswald-Medium.ttf");
const MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Medium.ttf");

pub fn load_bundled_fonts(cx: &mut gpui_kit::App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(SERIF_BLACK),
        Cow::Borrowed(OSWALD_BOLD),
        Cow::Borrowed(OSWALD_MEDIUM),
        Cow::Borrowed(MONO_MEDIUM),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("ww-launcher: 加载随仓字体失败：{error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_fonts_have_valid_headers() {
        assert!(SERIF_BLACK.starts_with(b"OTTO"));
        assert!(OSWALD_BOLD.starts_with(&[0, 1, 0, 0]));
        assert!(OSWALD_MEDIUM.starts_with(&[0, 1, 0, 0]));
        assert!(MONO_MEDIUM.starts_with(&[0, 1, 0, 0]));
        assert!(SERIF_BLACK.len() > 1_000_000);
    }
}
