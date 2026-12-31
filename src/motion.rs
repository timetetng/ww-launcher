use std::time::Duration;

use gpui_kit::{Animation, Pixels, SpringConfig, px, sampled_easing};

const SPRING: SpringConfig = SpringConfig::new(220.0, 24.0, 1.0);
const JELLY: SpringConfig = SpringConfig::new(340.0, 16.0, 1.0);

pub fn spring_animation() -> Animation {
    let (duration, easing) = sampled_easing(SPRING, 0.004);
    Animation::new(duration).with_easing(easing)
}

fn speed_factor(speed: u8) -> f32 {
    speed.clamp(50, 200) as f32 / 100.0
}

fn scaled(duration: Duration, speed: u8) -> Duration {
    Duration::from_secs_f32((duration.as_secs_f32() / speed_factor(speed)).max(0.05))
}

pub fn bezier_ease(points: [f32; 4], x: f32) -> f32 {
    let [x1, y1, x2, y2] = points;
    let x = x.clamp(0.0, 1.0);
    let cx = 3.0 * x1;
    let bx = 3.0 * (x2 - x1) - cx;
    let ax = 1.0 - cx - bx;
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut t = x;
    for _ in 0..24 {
        let current = ((ax * t + bx) * t + cx) * t;
        if current < x {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) * 0.5;
    }
    let cy = 3.0 * y1;
    let by = 3.0 * (y2 - y1) - cy;
    let ay = 1.0 - cy - by;
    ((ay * t + by) * t + cy) * t
}

pub fn curve_points(curve: &str, custom: [f32; 4]) -> [f32; 4] {
    match curve {
        "bezier-out" => [0.16, 1.0, 0.3, 1.0],
        "bezier-in-out" => [0.65, 0.0, 0.35, 1.0],
        "bezier-in" => [0.55, 0.0, 1.0, 0.45],
        "linear" => [0.0, 0.0, 1.0, 1.0],
        "jelly" => [0.34, 1.56, 0.64, 1.0],
        _ => custom,
    }
}

fn bezier_easing(curve: &str, points: [f32; 4]) -> Box<dyn Fn(f32) -> f32> {
    if curve == "jelly" {
        let (_, easing) = sampled_easing(JELLY, 0.004);
        Box::new(easing)
    } else {
        Box::new(move |x| bezier_ease(points, x))
    }
}

pub fn page_enter_animation(curve: &str, points: [f32; 4], speed: u8) -> Animation {
    let base = if curve == "jelly" {
        let (duration, _) = sampled_easing(JELLY, 0.004);
        duration
    } else {
        Duration::from_millis(360)
    };
    Animation::new(scaled(base, speed)).with_easing(bezier_easing(curve, points))
}

pub fn page_exit_animation(curve: &str, points: [f32; 4], speed: u8) -> Animation {
    let base = if curve == "jelly" {
        Duration::from_millis(220)
    } else {
        Duration::from_millis(240)
    };
    Animation::new(scaled(base, speed)).with_easing(bezier_easing(curve, points))
}

pub fn page_timeout_ms(speed: u8) -> u64 {
    (1200.0 / speed_factor(speed)).round() as u64
}

pub fn activity_enter_animation() -> Animation {
    Animation::new(Duration::from_millis(240))
        .with_easing(Box::new(|x| bezier_ease([0.22, 1.0, 0.36, 1.0], x)))
}

pub fn activity_leave_animation() -> Animation {
    Animation::new(Duration::from_millis(360))
        .with_easing(Box::new(|x| bezier_ease([0.4, 0.0, 0.2, 1.0], x)))
}

pub fn enter_alpha(delta: f32) -> f32 {
    delta.clamp(0.0, 1.0)
}

pub fn enter_offset(delta: f32, distance: f32) -> Pixels {
    px((1.0 - delta.clamp(0.0, 1.5)) * distance)
}

pub fn exit_alpha(delta: f32) -> f32 {
    (1.0 - delta).clamp(0.0, 1.0)
}

pub fn exit_offset(delta: f32, distance: f32) -> Pixels {
    px(-delta.clamp(0.0, 1.5) * distance)
}
