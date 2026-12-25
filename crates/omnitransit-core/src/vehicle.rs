//! Road vehicle physics on flat ground.
//!
//! A two-axle ("bicycle") model: each axle has one tyre that resists sliding
//! sideways up to the grip limit. Heading is in radians clockwise from north
//! (-z), the same as the camera yaw.

use crate::position::WorldPosition;

const GRAVITY: f64 = 9.81;

#[derive(Debug, Clone, Copy)]
pub struct VehicleSpec {
    /// Kilograms.
    pub mass: f64,
    /// Yaw inertia in kg m².
    pub inertia: f64,
    /// Metres from the origin to the front axle.
    pub front_axle: f64,
    /// Metres from the origin to the rear axle.
    pub rear_axle: f64,
    /// Largest front wheel angle in radians.
    pub max_steer: f64,
    /// Sideways force per radian of slip, per axle, in newtons.
    pub cornering_stiffness: f64,
    /// Tyre friction coefficient on a dry road.
    pub grip: f64,
    /// Half width and half length of the body in metres.
    pub half_size: (f64, f64),
}

impl VehicleSpec {
    /// A fictional 12 m, two-axle city bus.
    pub const CITY_BUS: Self = Self {
        mass: 12_500.0,
        inertia: 170_000.0,
        front_axle: 3.4,
        rear_axle: 2.7,
        max_steer: 0.80,
        cornering_stiffness: 280_000.0,
        grip: 0.8,
        half_size: (1.28, 6.0),
    };
}

/// Forces from the drivetrain and brakes, in newtons.
#[derive(Debug, Clone, Copy, Default)]
pub struct Forces {
    /// Positive pushes forward, negative pushes backwards.
    pub drive: f64,
    /// Always slows the vehicle; never reverses it.
    pub brake: f64,
}

/// A static box on the ground that the vehicle cannot pass through.
#[derive(Debug, Clone, Copy)]
pub struct Obstacle {
    pub x: f64,
    pub z: f64,
    /// Half extents along the box's own axes.
    pub half: (f64, f64),
    /// Turn of the box's first axis from x towards z, in radians.
    pub angle: f64,
}

impl Obstacle {
    /// A thin wall from `a` to `b`, given as (x, z).
    pub fn wall(a: (f64, f64), b: (f64, f64)) -> Self {
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        Self {
            x: (a.0 + b.0) / 2.0,
            z: (a.1 + b.1) / 2.0,
            half: (dx.hypot(dz) / 2.0, 0.15),
            angle: dz.atan2(dx),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Vehicle {
    pub spec: VehicleSpec,
    pub position: WorldPosition,
    pub heading: f64,
    /// Speed along the nose in m/s; negative when rolling backwards.
    pub forward_speed: f64,
    /// Speed to the right in m/s.
    pub side_speed: f64,
    /// Radians per second, clockwise.
    pub yaw_rate: f64,
    /// Front wheel angle in radians, positive to the right.
    pub steer_angle: f64,
    /// Total wheel rotation in radians, for drawing.
    pub wheel_angle: f64,
}

impl Vehicle {
    pub fn new(spec: VehicleSpec, position: WorldPosition, heading: f64) -> Self {
        Self {
            spec,
            position,
            heading,
            forward_speed: 0.0,
            side_speed: 0.0,
            yaw_rate: 0.0,
            steer_angle: 0.0,
            wheel_angle: 0.0,
        }
    }

    pub fn speed_kmh(&self) -> f64 {
        self.forward_speed.abs() * 3.6
    }

    /// Unit vectors (x, z) pointing forward and right.
    fn axes(&self) -> ((f64, f64), (f64, f64)) {
        let (s, c) = self.heading.sin_cos();
        ((s, -c), (c, s))
    }

    /// Advances by `dt` seconds. Use small fixed steps (about 1/120 s).
    /// Returns true if an obstacle stopped the vehicle.
    pub fn step(&mut self, forces: Forces, steer: f64, dt: f64, obstacles: &[Obstacle]) -> bool {
        let before = *self;
        self.integrate(forces, steer, dt);
        if obstacles.iter().any(|o| self.overlaps(o)) {
            *self = Self {
                forward_speed: 0.0,
                side_speed: 0.0,
                yaw_rate: 0.0,
                steer_angle: self.steer_angle,
                ..before
            };
            return true;
        }
        false
    }

    fn integrate(&mut self, forces: Forces, steer: f64, dt: f64) {
        let spec = self.spec;
        // The steering wheel takes time to turn.
        let target = steer.clamp(-1.0, 1.0) * spec.max_steer;
        let max_change = 0.9 * dt;
        self.steer_angle += (target - self.steer_angle).clamp(-max_change, max_change);

        let speed = self.forward_speed;
        let drag = 3.6 * speed * speed.abs();
        let pushed = speed + (forces.drive - drag) / spec.mass * dt;
        // Brakes and rolling resistance only ever slow the bus, never reverse it.
        let resist = (forces.brake + 0.008 * spec.mass * GRAVITY) / spec.mass * dt;
        let mut forward = pushed.signum() * (pushed.abs() - resist).max(0.0);

        let wheelbase = spec.front_axle + spec.rear_axle;
        // Below walking pace slip angles are meaningless, so follow the geometry.
        if forward.abs() < 1.5 {
            self.yaw_rate = forward * self.steer_angle.tan() / wheelbase;
            self.side_speed = self.yaw_rate * spec.rear_axle;
        } else {
            let limit = |axle_share: f64| spec.grip * spec.mass * GRAVITY * axle_share;
            let tyre = |slip: f64, share: f64| {
                (-spec.cornering_stiffness * slip).clamp(-limit(share), limit(share))
            };
            let sign = forward.signum();
            let front_slip = ((self.side_speed + spec.front_axle * self.yaw_rate) / forward.abs())
                .atan()
                - self.steer_angle * sign;
            let rear_slip =
                ((self.side_speed - spec.rear_axle * self.yaw_rate) / forward.abs()).atan();
            // Less grip in front, so the bus runs wide instead of spinning.
            let front = tyre(front_slip, 0.85 * spec.rear_axle / wheelbase);
            let rear = tyre(rear_slip, spec.front_axle / wheelbase);
            self.side_speed += ((front + rear) / spec.mass - forward * self.yaw_rate) * dt;
            self.yaw_rate += (spec.front_axle * front - spec.rear_axle * rear) / spec.inertia * dt;
            // Turning costs a little speed.
            forward -= sign * (front * self.steer_angle.sin()).abs() / spec.mass * dt * 0.5;
        }
        self.forward_speed = forward;

        let ((fx, fz), (rx, rz)) = self.axes();
        self.position.x += (fx * forward + rx * self.side_speed) * dt;
        self.position.z += (fz * forward + rz * self.side_speed) * dt;
        self.heading = (self.heading + self.yaw_rate * dt).rem_euclid(std::f64::consts::TAU);
        self.wheel_angle =
            (self.wheel_angle + forward * dt / 0.48).rem_euclid(std::f64::consts::TAU);
    }

    /// Separating axis test between the body and an obstacle, seen from above.
    pub fn overlaps(&self, obstacle: &Obstacle) -> bool {
        let (forward, right) = self.axes();
        let (half_width, half_length) = self.spec.half_size;
        let delta = (obstacle.x - self.position.x, obstacle.z - self.position.z);
        // Most obstacles are far away: rule them out cheaply.
        let reach = half_length + half_width + obstacle.half.0 + obstacle.half.1;
        if delta.0.abs() > reach || delta.1.abs() > reach {
            return false;
        }
        let (sin, cos) = obstacle.angle.sin_cos();
        let (u, v) = ((cos, sin), (-sin, cos));
        [u, v, forward, right].iter().all(|axis| {
            let dot = |v: (f64, f64)| (v.0 * axis.0 + v.1 * axis.1).abs();
            let body = half_length * dot(forward) + half_width * dot(right);
            let other = obstacle.half.0 * dot(u) + obstacle.half.1 * dot(v);
            dot(delta) <= body + other
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 120.0;

    fn bus() -> Vehicle {
        Vehicle::new(VehicleSpec::CITY_BUS, WorldPosition::default(), 0.0)
    }

    fn drive(bus: &mut Vehicle, drive: f64, brake: f64, steer: f64, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            bus.step(Forces { drive, brake }, steer, DT, &[]);
        }
    }

    #[test]
    fn brakes_to_a_stop_without_creeping() {
        let mut bus = bus();
        drive(&mut bus, 20_000.0, 0.0, 0.0, 10.0);
        assert!(bus.position.z < -30.0 && bus.position.x.abs() < 1e-6);
        drive(&mut bus, 0.0, 75_000.0, 0.0, 5.0);
        assert_eq!(bus.forward_speed, 0.0);
        let stopped = bus.position;
        drive(&mut bus, 0.0, 0.0, 1.0, 5.0);
        assert_eq!(bus.position, stopped);
    }

    #[test]
    fn turns_right_and_stays_stable_at_speed() {
        let mut bus = bus();
        drive(&mut bus, 9_000.0, 0.0, 1.0, 4.0);
        assert!(bus.yaw_rate > 0.0 && bus.position.x > 0.0);
        drive(&mut bus, 8_000.0, 0.0, 0.0, 15.0);
        drive(&mut bus, 5_000.0, 0.0, -0.3, 10.0);
        assert!(bus.yaw_rate < 0.0 && bus.yaw_rate > -1.0);
        assert!(bus.side_speed.abs() < 3.0);
    }

    #[test]
    fn stops_at_a_wall() {
        let mut bus = bus();
        let wall = [Obstacle {
            x: 0.0,
            z: -20.0,
            half: (10.0, 0.5),
            angle: 0.0,
        }];
        let forces = Forces {
            drive: 22_000.0,
            brake: 0.0,
        };
        let mut hit = false;
        for _ in 0..1200 {
            hit |= bus.step(forces, 0.0, DT, &wall);
        }
        assert!(hit && !bus.overlaps(&wall[0]));
        assert!(bus.position.z > -20.0 && bus.position.z < -12.0);
    }
}
