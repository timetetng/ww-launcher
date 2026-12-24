use std::f32::consts::TAU;

use gpui_kit::{Animation, Pixels, SpringConfig, px, sampled_easing};

const SPRING: SpringConfig = SpringConfig::new(220.0, 24.0, 1.0);

pub fn spring_animation() -> Animation {
    let (duration, easing) = sampled_easing(SPRING, 0.004);
    Animation::new(duration).with_easing(easing)
}

pub fn enter_alpha(delta: f32) -> f32 {
    delta.clamp(0.0, 1.0)
}

pub fn enter_offset(delta: f32, distance: f32) -> Pixels {
    px((1.0 - delta.clamp(0.0, 1.15)) * distance)
}

pub fn wave_level(index: usize, phase: f32) -> f32 {
    let primary = (phase * TAU + index as f32 * 0.52).sin();
    let secondary = (phase * TAU * 2.0 + index as f32 * 0.31).sin();
    0.5 + 0.32 * primary + 0.18 * secondary
}
