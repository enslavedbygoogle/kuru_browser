/// Cubic Bézier curve parameterization for UI animations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicBezierCurve {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl CubicBezierCurve {
    pub const fn new(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }

    /// Approximate 1D cubic bezier progression `B(t)` for `t` in [0.0 .. 1.0].
    pub fn evaluate_progress(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let one_minus_t = 1.0 - t;
        // B(t) = 3(1-t)^2 * t * y1 + 3(1-t) * t^2 * y2 + t^3
        3.0 * one_minus_t * one_minus_t * t * self.y1
            + 3.0 * one_minus_t * t * t * self.y2
            + t * t * t
    }
}

// Locked Motion Profiles
pub const CURVE_SNAP: CubicBezierCurve = CubicBezierCurve::new(0.2, 0.0, 0.0, 1.0);
pub const CURVE_STANDARD: CubicBezierCurve = CubicBezierCurve::new(0.4, 0.0, 0.2, 1.0);
pub const CURVE_DRAWER: CubicBezierCurve = CubicBezierCurve::new(0.0, 0.0, 0.2, 1.0);
pub const CURVE_FIND: CubicBezierCurve = CubicBezierCurve::new(0.1, 0.9, 0.2, 1.0);

pub const DURATION_SNAP_MS: u32 = 150;
pub const DURATION_STANDARD_MS: u32 = 200;
pub const DURATION_DRAWER_MS: u32 = 250;
pub const DURATION_FIND_MS: u32 = 180;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bezier_boundaries() {
        assert_eq!(CURVE_STANDARD.evaluate_progress(0.0), 0.0);
        assert!((CURVE_STANDARD.evaluate_progress(1.0) - 1.0).abs() < 1e-4);
    }
}
