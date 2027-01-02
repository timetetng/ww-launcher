use std::path::Path;

use gpui_kit::{Hsla, rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThemeColors {
    pub ink: [u8; 3],
    pub ink1: [u8; 3],
    pub ink2: [u8; 3],
    pub ink3: [u8; 3],
    pub panel: [u8; 3],
    pub panel_strong: [u8; 3],
    pub accent: [u8; 3],
    pub accent_bright: [u8; 3],
    pub accent_ink: [u8; 3],
    pub mist: [u8; 3],
    pub mist2: [u8; 3],
    pub mist3: [u8; 3],
    pub gold: [u8; 3],
    pub coral: [u8; 3],
}

impl ThemeColors {
    fn default_dark() -> Self {
        Self {
            ink: [0x06, 0x13, 0x1f],
            ink1: [0x08, 0x17, 0x24],
            ink2: [0x0b, 0x1e, 0x2e],
            ink3: [0x0e, 0x24, 0x36],
            panel: [0x08, 0x17, 0x24],
            panel_strong: [0x0b, 0x1e, 0x2e],
            accent: [0x91, 0xdd, 0xd6],
            accent_bright: [0xc1, 0xf3, 0xee],
            accent_ink: [0x05, 0x22, 0x2a],
            mist: [0xef, 0xf6, 0xf3],
            mist2: [0xc3, 0xd5, 0xd9],
            mist3: [0x9d, 0xb5, 0xbd],
            gold: [0xe7, 0xcb, 0x97],
            coral: [0xff, 0xad, 0xa4],
        }
    }
}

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

fn color(rgb: [u8; 3], alpha: u8) -> Hsla {
    Hsla::from(rgba(
        ((rgb[0] as u32) << 24) | ((rgb[1] as u32) << 16) | ((rgb[2] as u32) << 8) | alpha as u32,
    ))
}

impl Palette {
    fn from_theme(theme: &ThemeColors) -> Self {
        Self {
            ink: color(theme.ink, 255),
            panel: color(theme.panel, 235),
            panel_strong: color(theme.panel_strong, 209),
            chip_hover: color(theme.panel_strong, 245),
            border: color(theme.accent_bright, 61),
            border_soft: color(theme.accent_bright, 36),
            accent: color(theme.accent, 255),
            accent_hover: color(theme.accent_bright, 255),
            gold: color(theme.gold, 255),
            on_accent: color(theme.accent_ink, 255),
            text: color(theme.mist, 255),
            text_secondary: color(theme.mist2, 255),
            text_muted: color(theme.mist3, 255),
            text_faint: color(theme.mist3, 255),
            selected: color(theme.accent, 33),
            selected_border: color(theme.accent, 66),
            row_hover: color(theme.accent, 23),
            nav: color(theme.panel, 224),
            input: color(theme.panel_strong, 209),
            surface_dim: color(theme.panel, 224),
            primary_container: color(theme.accent, 33),
            on_primary_container: color(theme.accent_bright, 255),
            secondary_container: color(theme.ink3, 255),
            wave_track: color(theme.ink3, 191),
            error: color(theme.coral, 255),
            error_container: Hsla::from(rgba(0x7B3631E6)),
            on_error_container: Hsla::from(rgba(0xFFD0CAFF)),
            success: Hsla::from(rgba(0x9DDFA0FF)),
            scrim: Hsla::from(rgba(0x00000099)),
            toast: color(theme.panel_strong, 245),
            card_bg: color(theme.panel, 235),
            glass_bg: color(theme.panel, 235),
            soft_bg: color(theme.panel_strong, 184),
        }
    }

    pub fn with_glass(mut self, opacity_percent: u8) -> Self {
        let factor = opacity_percent.clamp(30, 100) as f32 / 70.0;
        let scale = |color: Hsla| {
            let mut color = color;
            let min = if color.a >= 0.28 { 0.28 } else { 0.0 };
            color.a = (color.a * factor).clamp(min, 0.98);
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

fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    value.max(min).min(max)
}

fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let hue = ((hue % 360.0) + 360.0) % 360.0;
    let saturation = clamp_f32(saturation, 0.0, 1.0);
    let lightness = clamp_f32(lightness, 0.0, 1.0);
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let hp = hue / 60.0;
    let x = chroma * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    [
        ((r + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((g + m).clamp(0.0, 1.0) * 255.0).round() as u8,
        ((b + m).clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

fn rgb_to_hsl(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let delta = max - min;
    if delta < 1e-6 {
        return (0.0, 0.0, lightness);
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs()).max(1e-6);
    let hue = if (max - r).abs() < 1e-6 {
        let mut h = ((g - b) / delta) % 6.0;
        if h < 0.0 {
            h += 6.0;
        }
        h * 60.0
    } else if (max - g).abs() < 1e-6 {
        ((b - r) / delta + 2.0) * 60.0
    } else {
        ((r - g) / delta + 4.0) * 60.0
    };
    (hue, clamp_f32(saturation, 0.0, 1.0), lightness)
}

fn relative_luminance(rgb: [u8; 3]) -> f32 {
    fn linear(channel: u8) -> f32 {
        let value = channel as f32 / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
}

fn tone_at_luminance(hue: f32, saturation: f32, target: f32) -> [u8; 3] {
    let mut best = hsl_to_rgb(hue, saturation, 0.5);
    let mut best_delta = (relative_luminance(best) - target).abs();
    for step in 1..=49 {
        let candidate = hsl_to_rgb(hue, saturation, step as f32 * 0.02);
        let delta = (relative_luminance(candidate) - target).abs();
        if delta < best_delta {
            best_delta = delta;
            best = candidate;
        }
    }
    best
}

fn extract_theme_from_image(image_pixels: &image::RgbImage) -> Result<ThemeColors, &'static str> {
    let mut total = 0u64;
    let mut sums = [0u64; 3];
    let mut bins = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 18];
    for pixel in image_pixels.pixels() {
        let rgb = [pixel.0[0], pixel.0[1], pixel.0[2]];
        total += 1;
        for (index, value) in sums.iter_mut().enumerate() {
            *value += rgb[index] as u64;
        }
        let (hue, saturation, lightness) = rgb_to_hsl(rgb);
        if saturation >= 0.16 && (0.08..=0.95).contains(&lightness) {
            let weight = saturation * (0.4 + lightness.min(0.8));
            let slot = ((hue / 360.0) * 18.0).floor() as usize % 18;
            let bin = &mut bins[slot];
            bin.0 += weight;
            bin.1 += rgb[0] as f32 * weight;
            bin.2 += rgb[1] as f32 * weight;
            bin.3 += rgb[2] as f32 * weight;
        }
    }
    if total == 0 {
        return Err("图片里没有可用的像素");
    }
    let average = [
        (sums[0] / total) as u8,
        (sums[1] / total) as u8,
        (sums[2] / total) as u8,
    ];
    let (avg_hue, avg_sat, _) = rgb_to_hsl(average);
    let mut best = bins[0];
    for bin in bins.iter().skip(1) {
        if bin.0 > best.0 {
            best = *bin;
        }
    }
    let (accent_hue, accent_sat) = if best.0 > 0.0 {
        let raw = [
            (best.1 / best.0).round().clamp(0.0, 255.0) as u8,
            (best.2 / best.0).round().clamp(0.0, 255.0) as u8,
            (best.3 / best.0).round().clamp(0.0, 255.0) as u8,
        ];
        let (hue, saturation, _) = rgb_to_hsl(raw);
        (hue, clamp_f32(saturation.max(0.45), 0.45, 0.82))
    } else {
        let hue = if avg_sat > 0.05 { avg_hue } else { 195.0 };
        (hue, 0.42)
    };

    let accent = tone_at_luminance(accent_hue, accent_sat, 0.56);
    let accent_bright = tone_at_luminance(accent_hue, accent_sat * 0.9, 0.72);
    let accent_ink = tone_at_luminance(accent_hue, (accent_sat * 0.75).min(0.6), 0.012);

    let base_hue = if avg_sat > 0.04 { avg_hue } else { accent_hue };
    let base_sat = clamp_f32(avg_sat * 0.9, 0.18, 0.52);
    let ink = hsl_to_rgb(base_hue, base_sat, 0.045);
    let ink1 = hsl_to_rgb(base_hue, base_sat, 0.062);
    let ink2 = hsl_to_rgb(base_hue, base_sat, 0.085);
    let ink3 = hsl_to_rgb(base_hue, base_sat * 0.9, 0.12);

    let mist = hsl_to_rgb(accent_hue, 0.32, 0.96);
    let mist2 = hsl_to_rgb(accent_hue, 0.28, 0.86);
    let mist3 = hsl_to_rgb(accent_hue, 0.24, 0.72);
    let gold = hsl_to_rgb(42.0, 0.55, 0.74);
    let coral = hsl_to_rgb(6.0, 0.90, 0.82);

    Ok(ThemeColors {
        ink,
        ink1,
        ink2,
        ink3,
        panel: ink1,
        panel_strong: ink2,
        accent,
        accent_bright,
        accent_ink,
        mist,
        mist2,
        mist3,
        gold,
        coral,
    })
}

pub fn extract_theme(path: &Path) -> Result<ThemeColors, String> {
    let image = image::open(path).map_err(|error| format!("无法读取图片：{error}"))?;
    let thumb = image.thumbnail(128, 128).to_rgb8();
    extract_theme_from_image(&thumb).map_err(ToString::to_string)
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

pub fn theme_from_rgb(rgb: [u8; 3]) -> ThemeColors {
    let (hue, saturation, _) = rgb_to_hsl(rgb);
    let accent_hue = if saturation > 0.04 { hue } else { 195.0 };
    let accent_sat = clamp_f32(saturation.max(0.45), 0.45, 0.82);
    let base_sat = clamp_f32(saturation * 0.9, 0.18, 0.52);
    ThemeColors {
        ink: hsl_to_rgb(accent_hue, base_sat, 0.045),
        ink1: hsl_to_rgb(accent_hue, base_sat, 0.062),
        ink2: hsl_to_rgb(accent_hue, base_sat, 0.085),
        ink3: hsl_to_rgb(accent_hue, base_sat * 0.9, 0.12),
        panel: hsl_to_rgb(accent_hue, base_sat, 0.062),
        panel_strong: hsl_to_rgb(accent_hue, base_sat, 0.085),
        accent: rgb,
        accent_bright: tone_at_luminance(accent_hue, accent_sat * 0.9, 0.72),
        accent_ink: tone_at_luminance(accent_hue, (accent_sat * 0.75).min(0.6), 0.012),
        mist: hsl_to_rgb(accent_hue, 0.32, 0.96),
        mist2: hsl_to_rgb(accent_hue, 0.28, 0.86),
        mist3: hsl_to_rgb(accent_hue, 0.24, 0.72),
        gold: hsl_to_rgb(42.0, 0.55, 0.74),
        coral: hsl_to_rgb(6.0, 0.90, 0.82),
    }
}

pub fn palette_from_rgb(rgb: [u8; 3]) -> Palette {
    palette_from_theme(&theme_from_rgb(rgb))
}

pub fn fallback_theme() -> ThemeColors {
    ThemeColors::default_dark()
}

pub fn fallback_palette() -> Palette {
    palette_from_theme(&fallback_theme())
}

pub fn builtin_theme(key: &str) -> Option<ThemeColors> {
    let theme = match key {
        "night" => ThemeColors {
            ink: [0x04, 0x06, 0x11],
            ink1: [0x08, 0x0d, 0x1a],
            ink2: [0x0e, 0x17, 0x28],
            ink3: [0x17, 0x24, 0x3a],
            panel: [0x08, 0x0c, 0x18],
            panel_strong: [0x0c, 0x12, 0x22],
            accent: [0x82, 0xd9, 0xe8],
            accent_bright: [0xb8, 0xee, 0xf4],
            accent_ink: [0x08, 0x18, 0x2a],
            mist: [0xf1, 0xf6, 0xfb],
            mist2: [0xd3, 0xe1, 0xed],
            mist3: [0xa9, 0xc0, 0xd4],
            gold: [0xe7, 0xcb, 0x97],
            coral: [0xff, 0xad, 0xa4],
        },
        "jade" => ThemeColors {
            ink: [0x04, 0x13, 0x12],
            ink1: [0x08, 0x20, 0x1c],
            ink2: [0x0d, 0x31, 0x2b],
            ink3: [0x15, 0x47, 0x3d],
            panel: [0x08, 0x1d, 0x1a],
            panel_strong: [0x0c, 0x29, 0x24],
            accent: [0x82, 0xe0, 0xc0],
            accent_bright: [0xc0, 0xf2, 0xdf],
            accent_ink: [0x06, 0x25, 0x1c],
            mist: [0xf0, 0xf8, 0xf3],
            mist2: [0xd0, 0xe7, 0xdc],
            mist3: [0xa5, 0xcb, 0xbd],
            gold: [0xe7, 0xcb, 0x97],
            coral: [0xff, 0xad, 0xa4],
        },
        "amber" => ThemeColors {
            ink: [0x16, 0x09, 0x08],
            ink1: [0x28, 0x11, 0x0d],
            ink2: [0x42, 0x1d, 0x15],
            ink3: [0x5e, 0x2c, 0x1f],
            panel: [0x24, 0x11, 0x0e],
            panel_strong: [0x36, 0x19, 0x13],
            accent: [0xf3, 0xbd, 0x94],
            accent_bright: [0xff, 0xd9, 0xb9],
            accent_ink: [0x2a, 0x14, 0x08],
            mist: [0xff, 0xf4, 0xeb],
            mist2: [0xf0, 0xd9, 0xc8],
            mist3: [0xd4, 0xb4, 0x9f],
            gold: [0xe7, 0xcb, 0x97],
            coral: [0xff, 0xad, 0xa4],
        },
        _ => return None,
    };
    Some(theme)
}

pub fn palette_from_theme(theme: &ThemeColors) -> Palette {
    Palette::from_theme(theme)
}

pub fn extract_palette(path: &Path) -> Palette {
    let fallback = fallback_palette();
    match extract_theme(path) {
        Ok(theme) => palette_from_theme(&theme),
        Err(error) => {
            eprintln!(
                "ww-launcher: 无法读取壁纸 {}（{error}），使用回退配色",
                path.display()
            );
            fallback
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn asset(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("wallpapers")
            .join(name)
    }

    #[test]
    fn hsv_round_trip_stays_close() {
        let original = [0x91, 0xdd, 0xd6];
        let (hue, saturation, lightness) = rgb_to_hsl(original);
        let round_trip = hsl_to_rgb(hue, saturation, lightness);
        for (left, right) in original.iter().zip(round_trip.iter()) {
            assert!((*left as i16 - *right as i16).abs() <= 1);
        }
    }

    fn expected(theme: ThemeColors) -> ThemeColors {
        theme
    }

    #[test]
    fn builtin_wallpapers_match_tauri_reference() {
        let night = extract_theme(&asset("night.png")).expect("night theme");
        assert_eq!(
            night,
            expected(ThemeColors {
                ink: [0x07, 0x0d, 0x10],
                ink1: [0x09, 0x12, 0x17],
                ink2: [0x0c, 0x18, 0x1f],
                ink3: [0x13, 0x22, 0x2a],
                panel: [0x09, 0x12, 0x17],
                panel_strong: [0x0c, 0x18, 0x1f],
                accent: [0x98, 0xcd, 0xeb],
                accent_bright: [0xc5, 0xe1, 0xf1],
                accent_ink: [0x0d, 0x1d, 0x26],
                mist: [0xf2, 0xf6, 0xf8],
                mist2: [0xd1, 0xde, 0xe5],
                mist3: [0xa6, 0xbc, 0xc9],
                gold: [0xe1, 0xcb, 0x98],
                coral: [0xfa, 0xb0, 0xa8],
            })
        );
        let jade = extract_theme(&asset("jade.png")).expect("jade theme");
        assert_eq!(
            jade,
            expected(ThemeColors {
                ink: [0x07, 0x10, 0x0e],
                ink1: [0x09, 0x16, 0x13],
                ink2: [0x0d, 0x1e, 0x1a],
                ink3: [0x14, 0x2a, 0x24],
                panel: [0x09, 0x16, 0x13],
                panel_strong: [0x0d, 0x1e, 0x1a],
                accent: [0x65, 0xd8, 0xc1],
                accent_bright: [0xb1, 0xe7, 0xdc],
                accent_ink: [0x0b, 0x1d, 0x1a],
                mist: [0xf2, 0xf8, 0xf7],
                mist2: [0xd1, 0xe5, 0xe1],
                mist3: [0xa6, 0xc9, 0xc2],
                gold: [0xe1, 0xcb, 0x98],
                coral: [0xfa, 0xb0, 0xa8],
            })
        );
        let amber = extract_theme(&asset("amber.png")).expect("amber theme");
        assert_eq!(
            amber,
            expected(ThemeColors {
                ink: [0x11, 0x0b, 0x06],
                ink1: [0x17, 0x0f, 0x09],
                ink2: [0x1f, 0x14, 0x0c],
                ink3: [0x2b, 0x1d, 0x12],
                panel: [0x17, 0x0f, 0x09],
                panel_strong: [0x1f, 0x14, 0x0c],
                accent: [0xdd, 0xc0, 0xa6],
                accent_bright: [0xea, 0xdb, 0xcd],
                accent_ink: [0x22, 0x19, 0x11],
                mist: [0xf8, 0xf5, 0xf2],
                mist2: [0xe5, 0xdb, 0xd1],
                mist3: [0xc9, 0xb7, 0xa6],
                gold: [0xe1, 0xcb, 0x98],
                coral: [0xfa, 0xb0, 0xa8],
            })
        );
    }

    #[test]
    fn builtin_wallpapers_use_tauri_static_themes() {
        let night = builtin_theme("night").expect("night theme");
        assert_eq!(night.ink, [0x04, 0x06, 0x11]);
        assert_eq!(night.panel, [0x08, 0x0c, 0x18]);
        assert_eq!(night.accent, [0x82, 0xd9, 0xe8]);
        assert_eq!(night.accent_bright, [0xb8, 0xee, 0xf4]);
        let jade = builtin_theme("jade").expect("jade theme");
        assert_eq!(jade.panel, [0x08, 0x1d, 0x1a]);
        assert_eq!(jade.accent, [0x82, 0xe0, 0xc0]);
        let amber = builtin_theme("amber").expect("amber theme");
        assert_eq!(amber.panel, [0x24, 0x11, 0x0e]);
        assert_eq!(amber.accent, [0xf3, 0xbd, 0x94]);
        assert!(builtin_theme("unknown").is_none());
    }

    #[test]
    fn extract_palette_uses_theme_tokens() {
        let theme = extract_theme(&asset("night.png")).expect("night theme");
        let palette = palette_from_theme(&theme);
        assert_eq!(palette.accent, color(theme.accent, 255));
        assert_eq!(palette.accent_hover, color(theme.accent_bright, 255));
        assert_eq!(palette.on_accent, color(theme.accent_ink, 255));
        assert_eq!(palette.text, color(theme.mist, 255));
        assert_eq!(palette.text_secondary, color(theme.mist2, 255));
        assert_eq!(palette.text_muted, color(theme.mist3, 255));
        assert_eq!(palette.gold, color(theme.gold, 255));
        assert_eq!(palette.error, color(theme.coral, 255));
    }

    #[test]
    fn grayscale_custom_color_uses_neutral_blue_hue() {
        let palette = palette_from_rgb([0x80, 0x80, 0x80]);
        assert_eq!(palette.accent, color([0x80, 0x80, 0x80], 255));
        assert_eq!(palette.text, color(hsl_to_rgb(195.0, 0.32, 0.96), 255));
        assert_eq!(palette.ink, color(hsl_to_rgb(195.0, 0.18, 0.045), 255));
    }

    #[test]
    fn surface_dim_uses_panel_tone() {
        let palette = palette_from_theme(&ThemeColors::default_dark());
        assert_eq!(palette.surface_dim, color([0x08, 0x17, 0x24], 224));
    }

    #[test]
    fn glass_opacity_scales_low_alpha_tokens() {
        let base = palette_from_theme(&ThemeColors::default_dark());
        let dim = base.with_glass(30);
        let normal = base.with_glass(70);
        let bright = base.with_glass(100);
        assert!((normal.selected.a - base.selected.a).abs() < 0.002);
        assert!((normal.primary_container.a - base.primary_container.a).abs() < 0.002);
        assert!(bright.selected.a > normal.selected.a);
        assert!(normal.selected.a > dim.selected.a);
    }
}
