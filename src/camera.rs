pub const MIN_ZOOM: f64 = 0.5;
pub const MAX_ZOOM: f64 = 3_000_000.0;
/// Шаг зума на одно «деление» колеса (в натуральном логарифме): 0.06 ≈ +6% за щелчок.
pub const ZOOM_STEP: f64 = 0.06;

/// Камера: центр в мировых единицах + масштаб (пикселей на единицу). f64 — без дрожания на больших зумах.
pub struct Camera {
    pub cx: f64,
    pub cy: f64,
    pub zoom: f64,
}

impl Camera {
    #[inline]
    pub fn to_screen(&self, x: f64, y: f64, w: f64, h: f64) -> (f64, f64) {
        (
            (x - self.cx) * self.zoom + w / 2.0,
            h / 2.0 - (y - self.cy) * self.zoom,
        )
    }
    #[inline]
    pub fn to_world(&self, sx: f64, sy: f64, w: f64, h: f64) -> (f64, f64) {
        (
            self.cx + (sx - w / 2.0) / self.zoom,
            self.cy - (sy - h / 2.0) / self.zoom,
        )
    }
}
