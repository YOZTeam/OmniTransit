//! A free-flying camera. Yaw 0 looks north (-z); positive pitch looks up.

use crate::position::WorldPosition;
use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub struct FlyCamera {
    pub position: WorldPosition,
    /// Radians, clockwise from north.
    pub yaw: f32,
    /// Radians.
    pub pitch: f32,
}

impl FlyCamera {
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(sy * cp, sp, -cy * cp)
    }

    pub fn right(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cy, 0.0, sy)
    }

    pub fn look(&mut self, yaw_delta: f32, pitch_delta: f32) {
        self.yaw = (self.yaw + yaw_delta).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch_delta).clamp(-1.5, 1.5);
    }

    /// `input` is (right, up, forward), each in -1..=1.
    pub fn advance(&mut self, input: Vec3, metres: f32) {
        let direction = self.right() * input.x + Vec3::Y * input.y + self.forward() * input.z;
        let step = direction.normalize_or_zero() * metres;
        self.position.x += f64::from(step.x);
        self.position.y += f64::from(step.y);
        self.position.z += f64::from(step.z);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_zero_looks_north_and_right_is_east() {
        let camera = FlyCamera {
            position: WorldPosition::default(),
            yaw: 0.0,
            pitch: 0.0,
        };
        assert!(camera.forward().abs_diff_eq(Vec3::NEG_Z, 1e-6));
        assert!(camera.right().abs_diff_eq(Vec3::X, 1e-6));
    }
}
