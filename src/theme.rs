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
}

fn hex(rgb: Rgb, alpha: u8) -> Hsla {
    Hsla::from(rgba(
        ((rgb.red as u32) << 24)
            | ((rgb.green as u32) << 16)
            | ((rgb.blue as u32) << 8)
            | alpha as u32,
    ))
}

fn white(alpha: u8) -> Hsla {
    Hsla::from(rgba(0xFFFFFF00 | alpha as u32))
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

        Self {
            ink: hex(n.tone(6), 255),
            panel: hex(n.tone(10), 178),
            panel_strong: hex(n.tone(8), 220),
            chip_hover: hex(nv.tone(25), 204),
            border: hex(nv.tone(80), 56),
            border_soft: hex(nv.tone(80), 30),
            accent: hex(p.tone(90), 255),
            accent_hover: hex(p.tone(95), 255),
            gold: hex(t3.tone(85), 255),
            on_accent: hex(p.tone(16), 255),
            text: hex(n.tone(98), 255),
            text_secondary: hex(n.tone(84), 255),
            text_muted: hex(n.tone(72), 255),
            text_faint: hex(n.tone(62), 255),
            selected: hex(p.tone(32), 186),
            selected_border: hex(p.tone(72), 150),
            row_hover: white(16),
            nav: hex(n.tone(5), 210),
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
        }
    }
}

pub fn extract_palette(path: &Path) -> Palette {
    let fallback = Palette::from_source(Rgb::new(0x7f, 0xe0, 0xe6));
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
