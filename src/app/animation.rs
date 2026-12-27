//! Spring animation (Stage 2 extraction from app.rs).

/// critical damping shrinking so the pill never squashes.
/// Spring model + tuning adopted from Notchi (MIT, see README
/// attribution): bouncy outline springs, critically damped
/// content opacity, momentum kept when targets change mid-flight.
#[derive(Clone, Copy)]
pub(super) struct Spring {
    pub(super) x: f32,
    pub(super) v: f32,
}
impl Spring {
    pub(super) fn new(x: f32) -> Self {
        Self { x, v: 0.0 }
    }
    pub(super) fn step(&mut self, target: f32, stiffness: f32, damping: f32, dt: f32) {
        // Fixed 1/240 sub-steps (Notchi's spring integrator):
        // identical motion at 60/120/144Hz, stable on dt spikes.
        let mut remaining = dt.clamp(0.0, 0.1);
        const H: f32 = 1.0 / 240.0;
        while remaining > 0.0 {
            let h = remaining.min(H);
            let a = stiffness * (target - self.x) - damping * self.v;
            self.v += a * h;
            self.x += self.v * h;
            remaining -= h;
        }
        if (self.x - target).abs() < 0.05 && self.v.abs() < 0.5 {
            self.x = target;
            self.v = 0.0;
        }
    }
    pub(super) fn settled(&self, target: f32) -> bool {
        (self.x - target).abs() < 0.05 && self.v.abs() < 0.5
    }
}
