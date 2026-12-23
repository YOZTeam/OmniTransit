//! World positions.
//!
//! Positions are stored in `f64` metres so they stay precise far from the
//! origin. Rendering uses `f32` offsets relative to the camera.

/// A position in world space, in metres (x east, y up, z south).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WorldPosition {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl WorldPosition {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Offset from `origin` (usually the camera), safe to send to the GPU.
    pub fn relative_to(self, origin: Self) -> [f32; 3] {
        [
            (self.x - origin.x) as f32,
            (self.y - origin.y) as f32,
            (self.z - origin.z) as f32,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_centimetres_far_from_origin() {
        let camera = WorldPosition::new(5_000_000.0, 0.0, -3_000_000.0);
        let object = WorldPosition::new(5_000_000.01, 1.0, -3_000_000.0);
        let [x, y, z] = object.relative_to(camera);
        assert!((x - 0.01).abs() < 1e-5);
        assert_eq!((y, z), (1.0, 0.0));
    }
}
