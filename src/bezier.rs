//! 贝塞尔曲线编辑器的坐标换算。

pub(crate) const BEZIER_CHART: f32 = 220.0;
pub(crate) const BEZIER_PAD: f32 = 14.0;
pub(crate) const BEZIER_Y_MIN: f32 = -1.0;
pub(crate) const BEZIER_Y_MAX: f32 = 2.0;

pub(crate) fn bezier_chart_point(x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
    let inner_w = (width - 2.0 * BEZIER_PAD).max(1.0);
    let inner_h = (height - 2.0 * BEZIER_PAD).max(1.0);
    let x = x.clamp(0.0, 1.0);
    let y = y.clamp(BEZIER_Y_MIN, BEZIER_Y_MAX);
    let px = BEZIER_PAD + x * inner_w;
    let py = BEZIER_PAD + (1.0 - (y - BEZIER_Y_MIN) / (BEZIER_Y_MAX - BEZIER_Y_MIN)) * inner_h;
    (px, py)
}

pub(crate) fn bezier_values_at(local_x: f32, local_y: f32, width: f32, height: f32) -> (f32, f32) {
    let inner_w = (width - 2.0 * BEZIER_PAD).max(1.0);
    let inner_h = (height - 2.0 * BEZIER_PAD).max(1.0);
    let x = ((local_x - BEZIER_PAD) / inner_w).clamp(0.0, 1.0);
    let ratio = (1.0 - (local_y - BEZIER_PAD) / inner_h).clamp(0.0, 1.0);
    let y = BEZIER_Y_MIN + ratio * (BEZIER_Y_MAX - BEZIER_Y_MIN);
    (x, y.clamp(BEZIER_Y_MIN, BEZIER_Y_MAX))
}

pub(crate) fn bezier_handle_positions(points: [f32; 4]) -> [(f32, f32); 2] {
    [
        bezier_chart_point(points[0], points[1], BEZIER_CHART, BEZIER_CHART),
        bezier_chart_point(points[2], points[3], BEZIER_CHART, BEZIER_CHART),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_values_to_chart_points_and_back() {
        let inner = BEZIER_CHART - 2.0 * BEZIER_PAD;
        assert_eq!(
            bezier_chart_point(0.0, 0.0, BEZIER_CHART, BEZIER_CHART),
            (
                BEZIER_PAD,
                BEZIER_PAD + (1.0 - (0.0 - BEZIER_Y_MIN) / (BEZIER_Y_MAX - BEZIER_Y_MIN)) * inner
            )
        );
        let (x, y) = bezier_values_at(BEZIER_PAD, BEZIER_PAD, BEZIER_CHART, BEZIER_CHART);
        assert!((x - 0.0).abs() < 1e-6);
        assert!((y - BEZIER_Y_MAX).abs() < 1e-6);
        let mid = bezier_values_at(
            BEZIER_CHART / 2.0,
            BEZIER_CHART / 2.0,
            BEZIER_CHART,
            BEZIER_CHART,
        );
        assert!((mid.0 - 0.5).abs() < 0.05);
        let handles = bezier_handle_positions([0.22, 1.0, 0.36, 1.0]);
        assert_eq!(handles.len(), 2);
    }
}
