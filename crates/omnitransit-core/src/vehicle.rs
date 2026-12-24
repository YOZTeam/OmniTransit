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
    /// Engine power at the wheels in watts.
    pub power: f64,
    /// Largest drive force in newtons.
    pub drive_force: f64,
    /// Largest service brake force in newtons.
    pub brake_force: f64,
    /// Sideways force per radian of slip, per axle, in newtons.
    pub cornering_stiffness: f64,
    /// Tyre friction coefficient on a dry road.
    pub grip: f64,
    /// Metres per second.
    pub max_reverse_speed: f64,
    /// The speed limiter cuts the engine here, in m/s.
    pub max_speed: f64,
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
        power: 200_000.0,
        drive_force: 22_000.0,
        brake_force: 75_000.0,
        cornering_stiffness: 280_000.0,
        grip: 0.8,
        max_reverse_speed: 3.0,
        max_speed: 25.0,
        half_size: (1.28, 6.0),
    };
}

/// What the driver is doing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Controls {
    /// 0..=1
    pub throttle: f64,
    /// 0..=1
    pub brake: f64,
    /// -1 (full left) ..= 1 (full right)
    pub steer: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gear {
    Drive,
    Reverse,
}

/// A static box on the ground that the vehicle cannot pass through.
#[derive(Debug, Clone, Copy)]
pub struct Obstacle {
    pub x: f64,
    pub z: f64,
    /// Half extents along x and z.
    pub half: (f64, f64),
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
    pub gear: Gear,
    pub parking_brake: bool,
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
            gear: Gear::Drive,
            parking_brake: true,
        }
    }

    pub fn speed_kmh(&self) -> f64 {
        self.forward_speed.abs() * 3.6
    }

    /// Switches between drive and reverse. Only works when almost stopped.
    pub fn toggle_reverse(&mut self) -> bool {
        if self.forward_speed.abs() > 0.3 {
            return false;
        }
        self.gear = match self.gear {
            Gear::Drive => Gear::Reverse,
            Gear::Reverse => Gear::Drive,
        };
        true
    }

    /// Unit vectors (x, z) pointing forward and right.
    fn axes(&self) -> ((f64, f64), (f64, f64)) {
        let (s, c) = self.heading.sin_cos();
        ((s, -c), (c, s))
    }

    /// Advances by `dt` seconds. Use small fixed steps (about 1/120 s).
    /// Returns true if an obstacle stopped the vehicle.
    pub fn step(&mut self, controls: Controls, dt: f64, obstacles: &[Obstacle]) -> bool {
        let before = *self;
        self.integrate(controls, dt);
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

    fn integrate(&mut self, controls: Controls, dt: f64) {
        let spec = self.spec;
        // The steering wheel takes time to turn.
        let target = controls.steer.clamp(-1.0, 1.0) * spec.max_steer;
        let max_change = 0.9 * dt;
        self.steer_angle += (target - self.steer_angle).clamp(-max_change, max_change);

        let speed = self.forward_speed;
        let direction = match self.gear {
            Gear::Drive => 1.0,
            Gear::Reverse => -1.0,
        };
        let too_fast = match self.gear {
            Gear::Drive => speed >= spec.max_speed,
            Gear::Reverse => -speed >= spec.max_reverse_speed,
        };
        let drive = if too_fast || self.parking_brake {
            0.0
        } else {
            let available = spec.drive_force.min(spec.power / speed.abs().max(1.0));
            direction * controls.throttle.clamp(0.0, 1.0) * available
        };
        let brake = if self.parking_brake {
            spec.brake_force
        } else {
            spec.brake_force * controls.brake.clamp(0.0, 1.0)
        };
        let drag = 3.6 * speed * speed.abs();
        let pushed = speed + (drive - drag) / spec.mass * dt;
        // Brakes and rolling resistance only ever slow the bus, never reverse it.
        let resist = (brake + 0.008 * spec.mass * GRAVITY) / spec.mass * dt;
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
        [(1.0, 0.0), (0.0, 1.0), forward, right].iter().all(|axis| {
            let dot = |v: (f64, f64)| (v.0 * axis.0 + v.1 * axis.1).abs();
            let body = half_length * dot(forward) + half_width * dot(right);
            let other = obstacle.half.0 * axis.0.abs() + obstacle.half.1 * axis.1.abs();
            dot(delta) <= body + other
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 120.0;

    fn bus() -> Vehicle {
        let mut bus = Vehicle::new(VehicleSpec::CITY_BUS, WorldPosition::default(), 0.0);
        bus.parking_brake = false;
        bus
    }

    fn drive(bus: &mut Vehicle, throttle: f64, brake: f64, steer: f64, seconds: f64) {
        let controls = Controls {
            throttle,
            brake,
            steer,
        };
        for _ in 0..(seconds / DT) as usize {
            bus.step(controls, DT, &[]);
        }
    }

    #[test]
    fn accelerates_like_a_city_bus_and_has_a_top_speed() {
        let mut bus = bus();
        drive(&mut bus, 1.0, 0.0, 0.0, 10.0);
        assert!(
            (35.0..60.0).contains(&bus.speed_kmh()),
            "{}",
            bus.speed_kmh()
        );
        drive(&mut bus, 1.0, 0.0, 0.0, 200.0);
        assert!(
            (85.0..91.0).contains(&bus.speed_kmh()),
            "{}",
            bus.speed_kmh()
        );
        assert!(bus.position.z < -100.0 && bus.position.x.abs() < 1e-6);
    }

    #[test]
    fn brakes_to_a_stop_without_creeping() {
        let mut bus = bus();
        drive(&mut bus, 1.0, 0.0, 0.0, 10.0);
        drive(&mut bus, 0.0, 1.0, 0.0, 5.0);
        assert_eq!(bus.forward_speed, 0.0);
        let stopped = bus.position;
        drive(&mut bus, 0.0, 0.0, 1.0, 5.0);
        assert_eq!(bus.position, stopped);
    }

    #[test]
    fn turns_right_and_stays_stable_at_speed() {
        let mut bus = bus();
        drive(&mut bus, 0.4, 0.0, 1.0, 4.0);
        assert!(bus.yaw_rate > 0.0 && bus.position.x > 0.0);
        drive(&mut bus, 1.0, 0.0, 0.0, 15.0);
        drive(&mut bus, 0.5, 0.0, -0.3, 10.0);
        assert!(bus.yaw_rate < 0.0 && bus.yaw_rate > -1.0);
        assert!(bus.side_speed.abs() < 3.0);
    }

    #[test]
    fn reverse_needs_a_stop_and_is_slow() {
        let mut bus = bus();
        drive(&mut bus, 1.0, 0.0, 0.0, 3.0);
        assert!(!bus.toggle_reverse());
        drive(&mut bus, 0.0, 1.0, 0.0, 5.0);
        assert!(bus.toggle_reverse());
        drive(&mut bus, 1.0, 0.0, 0.0, 10.0);
        assert!(bus.forward_speed < 0.0 && bus.forward_speed > -3.1);
    }

    #[test]
    fn parking_brake_holds() {
        let mut bus = bus();
        bus.parking_brake = true;
        drive(&mut bus, 1.0, 0.0, 0.0, 3.0);
        assert_eq!(bus.position, WorldPosition::default());
    }

    #[test]
    fn stops_at_a_wall() {
        let mut bus = bus();
        let wall = [Obstacle {
            x: 0.0,
            z: -20.0,
            half: (10.0, 0.5),
        }];
        let controls = Controls {
            throttle: 1.0,
            ..Controls::default()
        };
        let mut hit = false;
        for _ in 0..1200 {
            hit |= bus.step(controls, DT, &wall);
        }
        assert!(hit && !bus.overlaps(&wall[0]));
        assert!(bus.position.z > -20.0 && bus.position.z < -12.0);
    }
}
