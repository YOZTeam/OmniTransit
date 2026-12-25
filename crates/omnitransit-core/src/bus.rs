//! Bus systems: electrics, engine, automatic gearbox, compressed air, doors and
//! lights. They turn the driver's pedals into forces for [`Vehicle`].
//!
//! [`Vehicle`]: crate::vehicle::Vehicle

use crate::vehicle::Forces;

/// Everything the driver can switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Battery,
    Engine,
    Drive,
    Neutral,
    Reverse,
    ParkingBrake,
    DoorFront,
    DoorRear,
    Headlights,
    IndicatorLeft,
    IndicatorRight,
    Hazards,
    InteriorLight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selector {
    Drive,
    Neutral,
    Reverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Indicator {
    Off,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Door {
    pub wanted_open: bool,
    /// 0 closed ..= 1 open.
    pub position: f64,
}

pub const IDLE_RPM: f64 = 600.0;
const MAX_RPM: f64 = 2300.0;
const GEARS: [f64; 6] = [3.36, 1.91, 1.42, 1.0, 0.72, 0.62];
const REVERSE_RATIO: f64 = 4.24;
const FINAL_DRIVE: f64 = 6.2;
const WHEEL_RADIUS: f64 = 0.48;
const MAX_DRIVE_FORCE: f64 = 22_000.0;
const MAX_BRAKE_FORCE: f64 = 75_000.0;
/// Speed limiter, m/s.
const MAX_SPEED: f64 = 25.0;
const MAX_REVERSE_SPEED: f64 = 3.0;
/// Air pressures in bar.
pub const CUT_IN: f64 = 8.0;
pub const CUT_OUT: f64 = 10.0;
/// Below this the spring brakes apply by themselves.
pub const SPRING_PRESSURE: f64 = 5.5;
/// Seconds a door takes to open or close.
const DOOR_TIME: f64 = 1.8;

#[derive(Debug, Clone, Copy)]
pub struct Bus {
    pub battery: bool,
    pub engine: bool,
    pub selector: Selector,
    /// Forward gear, 1..=6.
    pub gear: usize,
    pub rpm: f64,
    /// Reservoir pressure in bar.
    pub air: f64,
    /// The driver's parking brake switch.
    pub parking_brake: bool,
    pub front_door: Door,
    pub rear_door: Door,
    pub headlights: bool,
    pub indicator: Indicator,
    pub hazards: bool,
    pub interior_light: bool,
    compressing: bool,
    last_pedal: f64,
    shift_time: f64,
    blink_time: f64,
}

impl Default for Bus {
    fn default() -> Self {
        Self::cold()
    }
}

impl Bus {
    /// Parked in the depot: everything off and the air partly leaked away.
    pub fn cold() -> Self {
        Self {
            battery: false,
            engine: false,
            selector: Selector::Neutral,
            gear: 1,
            rpm: 0.0,
            air: 4.0,
            parking_brake: true,
            front_door: Door::default(),
            rear_door: Door::default(),
            headlights: false,
            indicator: Indicator::Off,
            hazards: false,
            interior_light: false,
            compressing: true,
            last_pedal: 0.0,
            shift_time: 0.0,
            blink_time: 0.0,
        }
    }

    /// Operates a switch. `speed` is in m/s. The error says why nothing happened.
    pub fn apply(&mut self, action: Action, speed: f64) -> Result<(), &'static str> {
        let moving = speed.abs() > 0.3;
        let power = self.battery;
        let need_power = if power {
            Ok(())
        } else {
            Err("Turn the battery on first (B)")
        };
        match action {
            Action::Battery => {
                if moving {
                    return Err("Stop before cutting the power");
                }
                self.battery = !self.battery;
                if !self.battery {
                    self.engine = false;
                }
            }
            Action::Engine => {
                need_power?;
                if !self.engine && self.selector != Selector::Neutral {
                    return Err("Select N to start the engine (N)");
                }
                if self.engine && moving {
                    return Err("Stop before stopping the engine");
                }
                self.engine = !self.engine;
            }
            Action::Neutral => self.selector = Selector::Neutral,
            Action::Drive | Action::Reverse => {
                need_power?;
                if moving {
                    return Err("Stop before changing direction");
                }
                if !self.engine {
                    return Err("Start the engine first (I)");
                }
                self.selector = if action == Action::Drive {
                    Selector::Drive
                } else {
                    Selector::Reverse
                };
                self.gear = 1;
            }
            Action::ParkingBrake => {
                if self.parking_brake && self.air < SPRING_PRESSURE {
                    return Err("Not enough air to release the brake");
                }
                self.parking_brake = !self.parking_brake;
            }
            Action::DoorFront | Action::DoorRear => {
                need_power?;
                if moving {
                    return Err("Doors stay locked while moving");
                }
                if self.air < SPRING_PRESSURE {
                    return Err("Not enough air to move the doors");
                }
                let door = if action == Action::DoorFront {
                    &mut self.front_door
                } else {
                    &mut self.rear_door
                };
                door.wanted_open = !door.wanted_open;
            }
            Action::Headlights => {
                need_power?;
                self.headlights = !self.headlights;
            }
            Action::InteriorLight => {
                need_power?;
                self.interior_light = !self.interior_light;
            }
            Action::Hazards => self.hazards = !self.hazards,
            Action::IndicatorLeft | Action::IndicatorRight => {
                need_power?;
                let side = if action == Action::IndicatorLeft {
                    Indicator::Left
                } else {
                    Indicator::Right
                };
                self.indicator = if self.indicator == side {
                    Indicator::Off
                } else {
                    side
                };
                self.blink_time = 0.0;
            }
        }
        Ok(())
    }

    pub fn doors_open(&self) -> bool {
        [self.front_door, self.rear_door]
            .iter()
            .any(|d| d.wanted_open || d.position > 0.0)
    }

    /// Whether the (left, right) indicator lamps are lit at this moment.
    pub fn lamps(&self) -> (bool, bool) {
        // Hazards work without the battery switch, as on a real bus.
        let on = self.blink_time.fract() < 0.5;
        let left = self.hazards || (self.battery && self.indicator == Indicator::Left);
        let right = self.hazards || (self.battery && self.indicator == Indicator::Right);
        (on && left, on && right)
    }

    /// Advances the systems and returns the forces on the bus.
    /// `speed` is signed, in m/s; `throttle` and `brake` are 0..=1.
    pub fn step(&mut self, speed: f64, throttle: f64, brake: f64, dt: f64) -> Forces {
        let throttle = throttle.clamp(0.0, 1.0);
        let pedal = brake.clamp(0.0, 1.0);
        self.blink_time = (self.blink_time + dt * 1.5) % 3.0;

        // Compressed air: every new or harder brake application uses some.
        self.air -= (pedal - self.last_pedal).max(0.0) * 0.35;
        self.last_pedal = pedal;
        if self.engine {
            // The compressor cuts in at the lower pressure and fills to the top.
            if self.air <= CUT_IN {
                self.compressing = true;
            } else if self.air >= CUT_OUT {
                self.compressing = false;
            }
            if self.compressing {
                self.air += dt * (0.12 + 0.18 * self.rpm / MAX_RPM);
            }
        }
        for door in [&mut self.front_door, &mut self.rear_door] {
            let target = f64::from(u8::from(door.wanted_open));
            if door.position != target && self.battery {
                let step = dt / DOOR_TIME;
                if (target - door.position).abs() <= step {
                    door.position = target;
                } else {
                    door.position += step.copysign(target - door.position);
                    self.air -= dt * 0.08;
                }
            }
        }
        self.air = self.air.clamp(0.0, CUT_OUT);

        let drive = self.drive_force(speed, throttle, dt);

        let spring = self.parking_brake || self.air < SPRING_PRESSURE;
        // The stop brake holds the bus while a door is open.
        let stop_brake = self.doors_open() && speed.abs() < 1.0;
        let service = MAX_BRAKE_FORCE * pedal * (self.air / CUT_IN).min(1.0);
        let brake = if spring {
            MAX_BRAKE_FORCE
        } else if stop_brake {
            service.max(MAX_BRAKE_FORCE * 0.6)
        } else {
            service
        };
        Forces { drive, brake }
    }

    fn drive_force(&mut self, speed: f64, throttle: f64, dt: f64) -> f64 {
        if !self.engine {
            self.rpm = (self.rpm - dt * 1500.0).max(0.0);
            return 0.0;
        }
        let (ratio, direction) = match self.selector {
            Selector::Drive => (GEARS[self.gear - 1], 1.0),
            Selector::Reverse => (REVERSE_RATIO, -1.0),
            Selector::Neutral => {
                let target = IDLE_RPM + throttle * (MAX_RPM - IDLE_RPM);
                self.rpm += (target - self.rpm).clamp(-1200.0 * dt, 1800.0 * dt);
                return 0.0;
            }
        };
        let overall = ratio * FINAL_DRIVE;
        let wheel_rpm = speed.abs() / WHEEL_RADIUS * 60.0 / std::f64::consts::TAU * overall;
        // The torque converter lets the engine rev while the bus is slow.
        let slip_rpm = IDLE_RPM + throttle * 700.0;
        let target = wheel_rpm.max(slip_rpm).min(MAX_RPM);
        self.rpm += (target - self.rpm).clamp(-2500.0 * dt, 2500.0 * dt);

        self.shift_time = (self.shift_time - dt).max(0.0);
        if self.selector == Selector::Drive && self.shift_time == 0.0 {
            let up = 1300.0 + 700.0 * throttle;
            if wheel_rpm > up && self.gear < GEARS.len() {
                self.gear += 1;
                self.shift_time = 0.6;
            } else if wheel_rpm < 850.0 && self.gear > 1 {
                self.gear -= 1;
                self.shift_time = 0.6;
            }
        }

        let limit = if self.selector == Selector::Reverse {
            MAX_REVERSE_SPEED
        } else {
            MAX_SPEED
        };
        if speed * direction >= limit || self.doors_open() {
            return 0.0;
        }
        // Gear changes briefly soften the drive.
        let shifting = if self.shift_time > 0.35 { 0.4 } else { 1.0 };
        let force = torque(self.rpm) * overall * 0.9 / WHEEL_RADIUS;
        direction * throttle * shifting * force.min(MAX_DRIVE_FORCE)
    }
}

/// Full-load torque of a city bus diesel in newton metres.
fn torque(rpm: f64) -> f64 {
    let points = [
        (600.0, 700.0),
        (1000.0, 1100.0),
        (1700.0, 1100.0),
        (2300.0, 800.0),
    ];
    for pair in points.windows(2) {
        let [(r0, t0), (r1, t1)] = [pair[0], pair[1]];
        if rpm <= r1 {
            return t0 + (t1 - t0) * ((rpm - r0) / (r1 - r0)).max(0.0);
        }
    }
    800.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 120.0;

    fn wait(bus: &mut Bus, seconds: f64) {
        for _ in 0..(seconds / DT) as usize {
            bus.step(0.0, 0.0, 0.0, DT);
        }
    }

    fn started() -> Bus {
        let mut bus = Bus::cold();
        bus.apply(Action::Battery, 0.0).unwrap();
        bus.apply(Action::Engine, 0.0).unwrap();
        wait(&mut bus, 40.0);
        bus
    }

    #[test]
    fn start_up_needs_battery_then_air() {
        let mut bus = Bus::cold();
        assert!(bus.apply(Action::Engine, 0.0).is_err());
        assert!(bus.apply(Action::ParkingBrake, 0.0).is_err());
        bus = started();
        assert!((bus.air - CUT_OUT).abs() < 0.01, "{}", bus.air);
        bus.apply(Action::ParkingBrake, 0.0).unwrap();
        bus.apply(Action::Drive, 0.0).unwrap();
        assert_eq!(bus.step(0.0, 0.0, 0.0, DT).brake, 0.0);
    }

    #[test]
    fn braking_uses_air_and_low_air_applies_the_brakes() {
        let mut bus = started();
        bus.apply(Action::ParkingBrake, 0.0).unwrap();
        bus.engine = false;
        for _ in 0..20 {
            bus.step(0.0, 0.0, 1.0, DT);
            bus.step(0.0, 0.0, 0.0, DT);
        }
        assert!(bus.air < SPRING_PRESSURE);
        assert_eq!(bus.step(5.0, 0.0, 0.0, DT).brake, MAX_BRAKE_FORCE);
    }

    #[test]
    fn open_doors_block_driving_and_cannot_open_on_the_move() {
        let mut bus = started();
        assert!(bus.apply(Action::DoorFront, 5.0).is_err());
        bus.apply(Action::Drive, 0.0).unwrap();
        bus.apply(Action::ParkingBrake, 0.0).unwrap();
        bus.apply(Action::DoorFront, 0.0).unwrap();
        let forces = bus.step(0.0, 1.0, 0.0, DT);
        assert_eq!(forces.drive, 0.0);
        assert!(forces.brake > 0.0);
        wait(&mut bus, 3.0);
        assert_eq!(bus.front_door.position, 1.0);
    }

    #[test]
    fn gearbox_changes_up_with_speed() {
        let mut bus = started();
        bus.apply(Action::Drive, 0.0).unwrap();
        for i in 0..2400 {
            bus.step(f64::from(i) / 100.0, 1.0, 0.0, DT);
        }
        assert_eq!(bus.gear, 6);
        assert!(bus.rpm < MAX_RPM);
    }

    #[test]
    fn indicators_blink_and_cancel() {
        let mut bus = started();
        bus.apply(Action::IndicatorLeft, 0.0).unwrap();
        assert_eq!(bus.lamps(), (true, false));
        wait(&mut bus, 0.4);
        assert_eq!(bus.lamps(), (false, false));
        bus.apply(Action::IndicatorLeft, 0.0).unwrap();
        assert_eq!(bus.indicator, Indicator::Off);
    }
}
