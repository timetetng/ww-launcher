use std::path::Path;

use gpui_kit::{Hsla, rgba};
use image::imageops::FilterType;
use material_colors::color::Rgb;
use material_colors::image::extract_color;
use material_colors::theme::ThemeBuilder;

#[derive(Clone, Copy)]
pub struct Palette {
    pub ink: Hsla,
    pub panel: Hsla,
    pub panel_strong: Hsla,
    pub chip_hover: Hsla,
    pub border: Hsla,
    pub border_soft: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub gold: Hsla,
    pub on_accent: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_faint: Hsla,
    pub selected: Hsla,
    pub selected_border: Hsla,
    pub row_hover: Hsla,
    pub nav: Hsla,
    pub input: Hsla,
    pub surface_dim: Hsla,
    pub primary_container: Hsla,
    pub on_primary_container: Hsla,
    pub secondary_container: Hsla,
    pub wave_track: Hsla,
    pub error: Hsla,
    pub error_container: Hsla,
    pub on_error_container: Hsla,
    pub success: Hsla,
    pub scrim: Hsla,
    pub toast: Hsla,
    pub card_bg: Hsla,
    pub glass_bg: Hsla,
    pub soft_bg: Hsla,
}

fn hex(rgb: Rgb, alpha: u8) -> Hsla {
    Hsla::from(rgba(
        ((rgb.red as u32) << 24)
            | ((rgb.green as u32) << 16)
            | ((rgb.blue as u32) << 8)
            | alpha as u32,
    ))
}

fn mix_white(color: Hsla, amount: f32) -> Hsla {
    color.blend(Hsla::from(rgba(0xFFFFFFFF)).opacity(amount))
}

impl Palette {
    fn from_source(source: Rgb) -> Self {
        let theme = ThemeBuilder::with_source(source).build();
        #[allow(deprecated)]
        let palettes = &theme.palettes;
        let p = &palettes.primary;
        let n = &palettes.neutral;
        let nv = &palettes.neutral_variant;
        let t3 = &palettes.tertiary;

        let accent = hex(p.tone(90), 255);
        let accent_hover = mix_white(accent, 0.26);
        Self {
            ink: hex(n.tone(6), 255),
            panel: hex(n.tone(10), 178),
            panel_strong: hex(n.tone(8), 220),
            chip_hover: accent.opacity(0.18),
            border: hex(nv.tone(80), 56),
            border_soft: hex(nv.tone(80), 30),
            accent,
            accent_hover,
            gold: hex(t3.tone(85), 255),
            on_accent: hex(p.tone(16), 255),
            text: hex(n.tone(98), 255),
            text_secondary: hex(n.tone(84), 255),
            text_muted: hex(n.tone(72), 255),
            text_faint: hex(n.tone(62), 255),
            selected: hex(p.tone(32), 186),
            selected_border: hex(p.tone(72), 150),
            row_hover: accent.opacity(0.10),
            nav: hex(n.tone(5), 240),
            input: hex(n.tone(15), 225),
            surface_dim: hex(n.tone(8), 205),
            primary_container: hex(p.tone(28), 235),
            on_primary_container: hex(p.tone(92), 255),
            secondary_container: hex(nv.tone(28), 225),
            wave_track: hex(nv.tone(22), 190),
            error: Hsla::from(rgba(0xFFB4ABFF)),
            error_container: Hsla::from(rgba(0x8C1D18E6)),
            on_error_container: Hsla::from(rgba(0xFFDAD6FF)),
            success: Hsla::from(rgba(0x9DDFA0FF)),
            scrim: Hsla::from(rgba(0x00000099)),
            toast: hex(n.tone(16), 245),
            card_bg: rgba(0x061218E6).into(),
            glass_bg: rgba(0x061218F2).into(),
            soft_bg: rgba(0x0A171EE0).into(),
        }
    }

    pub fn with_glass(mut self, opacity_percent: u8) -> Self {
        let factor = opacity_percent.clamp(30, 100) as f32 / 70.0;
        let scale = |color: Hsla| {
            let mut color = color;
            color.a = (color.a * factor).clamp(0.28, 0.98);
            color
        };
        self.panel = scale(self.panel);
        self.panel_strong = scale(self.panel_strong);
        self.nav = scale(self.nav);
        self.input = scale(self.input);
        self.surface_dim = scale(self.surface_dim);
        self.primary_container = scale(self.primary_container);
        self.secondary_container = scale(self.secondary_container);
        self.wave_track = scale(self.wave_track);
        self.selected = scale(self.selected);
        self.toast = scale(self.toast);
        self.card_bg = scale(self.card_bg);
        self.glass_bg = scale(self.glass_bg);
        self.soft_bg = scale(self.soft_bg);
        self
    }
}

pub fn parse_hex_color(text: &str) -> Option<[u8; 3]> {
    let raw = text.trim().trim_start_matches('#');
    let expanded = if raw.len() == 3 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        raw.chars().flat_map(|c| [c, c]).collect::<String>()
    } else {
        raw.to_string()
    };
    if expanded.len() != 6 || !expanded.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&expanded[0..2], 16).ok()?;
    let g = u8::from_str_radix(&expanded[2..4], 16).ok()?;
    let b = u8::from_str_radix(&expanded[4..6], 16).ok()?;
    Some([r, g, b])
}

pub fn palette_from_rgb(rgb: [u8; 3]) -> Palette {
    Palette::from_source(Rgb::new(rgb[0], rgb[1], rgb[2]))
}

pub fn fallback_palette() -> Palette {
    palette_from_rgb([0x7f, 0xe0, 0xe6])
}

pub fn extract_palette(path: &Path) -> Palette {
    let fallback = fallback_palette();
    let image = match image::open(path) {
        Ok(image) => image,
        Err(error) => {
            eprintln!(
                "ww-launcher: 无法读取壁纸 {}（{error}），使用回退配色",
                path.display()
            );
            return fallback;
        }
    };
    let pixels: Vec<Rgb> = image
        .resize(96, 96, FilterType::Triangle)
        .to_rgb8()
        .pixels()
        .map(|pixel| Rgb::new(pixel[0], pixel[1], pixel[2]))
        .collect();
    if pixels.is_empty() {
        eprintln!(
            "ww-launcher: 壁纸 {} 没有可用像素，使用回退配色",
            path.display()
        );
        return fallback;
    }
    Palette::from_source(extract_color(&pixels))
}
