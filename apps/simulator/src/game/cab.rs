//! The cab: animates the named parts of the bus model and finds the switch
//! under the mouse.

use super::{Game, View};
use glam::{Mat4, Vec3};
use omnitransit_core::{
    bus::{Action, Selector},
    camera::FlyCamera,
};
use omnitransit_render::FOV_Y;

/// The driver's eyes, in bus coordinates.
pub const EYE: Vec3 = Vec3::new(-0.70, 2.02, -4.62);

/// Model node of each clickable switch.
pub const SWITCHES: [(&str, Action); 13] = [
    ("sw_battery", Action::Battery),
    ("sw_engine", Action::Engine),
    ("sw_headlights", Action::Headlights),
    ("sw_interior", Action::InteriorLight),
    ("sw_left", Action::IndicatorLeft),
    ("sw_right", Action::IndicatorRight),
    ("sw_hazards", Action::Hazards),
    ("sw_drive", Action::Drive),
    ("sw_neutral", Action::Neutral),
    ("sw_reverse", Action::Reverse),
    ("sw_door_front", Action::DoorFront),
    ("sw_door_rear", Action::DoorRear),
    ("sw_parking", Action::ParkingBrake),
];

pub fn name(action: Action) -> &'static str {
    match action {
        Action::Battery => "Battery",
        Action::Engine => "Engine",
        Action::Drive => "Drive",
        Action::Neutral => "Neutral",
        Action::Reverse => "Reverse",
        Action::ParkingBrake => "Parking brake",
        Action::DoorFront => "Front door",
        Action::DoorRear => "Rear door",
        Action::Headlights => "Headlights",
        Action::IndicatorLeft => "Left indicator",
        Action::IndicatorRight => "Right indicator",
        Action::Hazards => "Hazard lights",
        Action::InteriorLight => "Interior light",
    }
}

/// Where a point relative to the camera appears, as -1..=1 across and up.
#[cfg(test)]
pub fn project(camera: &FlyCamera, point: Vec3, aspect: f32) -> [f32; 2] {
    let (forward, right, up) = axes(camera);
    let depth = point.dot(forward);
    let half = (FOV_Y / 2.0).tan();
    [
        point.dot(right) / (depth * half * aspect),
        point.dot(up) / (depth * half),
    ]
}

fn axes(camera: &FlyCamera) -> (Vec3, Vec3, Vec3) {
    let forward = camera.forward();
    let right = camera.right();
    (forward, right, right.cross(forward))
}

impl Game {
    /// The switch at a screen position, given as -1..=1 across and up.
    pub fn pick(&self, at: [f32; 2], aspect: f32) -> Option<Action> {
        if self.view != View::Driver {
            return None;
        }
        let camera = self.camera();
        let (forward, right, up) = axes(&camera);
        let half = (FOV_Y / 2.0).tan();
        let ray = (forward + right * at[0] * half * aspect + up * at[1] * half).normalize();
        let mut best: Option<(f32, Action)> = None;
        for instance in &self.scene.instances[self.parts.clone()] {
            let Some(&(_, action)) = SWITCHES.iter().find(|(n, _)| *n == instance.name) else {
                continue;
            };
            let centre = instance.local.transform_point3(Vec3::ZERO)
                + Vec3::from(instance.position.relative_to(camera.position));
            // Distance from the ray to the middle of the switch.
            let miss = (centre - ray * centre.dot(ray)).length();
            if miss < 0.045 && best.is_none_or(|(d, _)| miss < d) {
                best = Some((miss, action));
            }
        }
        best.map(|(_, action)| action)
    }

    /// Remembers what the mouse is over, for the title.
    pub fn point_at(&mut self, at: Option<[f32; 2]>, aspect: f32) {
        self.hover = at.and_then(|at| self.pick(at, aspect));
    }

    /// Moves the bus model to match the physics and the switches.
    pub(super) fn pose(&mut self) {
        let heading = Mat4::from_rotation_y(-self.bus.heading as f32);
        let steer_angle = self.bus.steer_angle as f32;
        let steer = Mat4::from_rotation_y(-steer_angle);
        let spin = Mat4::from_rotation_x(-self.bus.wheel_angle as f32);
        let driver = self.view == View::Driver;
        let bus = self.systems;
        let (left, right) = bus.lamps();
        // A door leaf swings outwards about its hinge.
        let front = bus.front_door.position as f32 * 1.45;
        let rear = bus.rear_door.position as f32 * 1.45;
        // Needles point down-left at zero and sweep 270 degrees clockwise.
        let needle = |value: f64, full: f64| {
            let sweep = (value / full).clamp(0.0, 1.0) as f32 * 270.0;
            Mat4::from_rotation_z((135.0 - sweep).to_radians())
        };
        let lit = |on: bool| if on { 1.6 } else { 0.0 };
        for (instance, rest) in self.scene.instances[self.parts.clone()]
            .iter_mut()
            .zip(&self.rest)
        {
            let name = instance.name.as_str();
            let turn = match name {
                "wheel_fl" | "wheel_fr" => steer * spin,
                "wheel_rl" | "wheel_rr" => spin,
                "door_front_a" => Mat4::from_rotation_y(front),
                "door_front_b" => Mat4::from_rotation_y(-front),
                "door_rear_a" => Mat4::from_rotation_y(rear),
                "door_rear_b" => Mat4::from_rotation_y(-rear),
                "steering_wheel" => Mat4::from_rotation_z(-steer_angle * 8.0),
                "needle_speed" => needle(self.bus.speed_kmh(), 100.0),
                "needle_rpm" => needle(bus.rpm, 3000.0),
                "needle_air" => needle(bus.air, 12.0),
                _ => Mat4::IDENTITY,
            };
            instance.position = self.bus.position;
            instance.local = heading * *rest * turn;
            instance.glow = match name {
                "lamp_head" => lit(bus.headlights),
                "lamp_tail" => lit(bus.headlights),
                "lamp_left" => lit(left),
                "lamp_right" => lit(right),
                "lamp_interior" => lit(bus.interior_light),
                _ if name.starts_with("sw_") => {
                    let on = match name {
                        "sw_battery" => bus.battery,
                        "sw_engine" => bus.engine,
                        "sw_headlights" => bus.headlights,
                        "sw_interior" => bus.interior_light,
                        "sw_left" => left,
                        "sw_right" => right,
                        "sw_hazards" => bus.hazards && left,
                        "sw_drive" => bus.selector == Selector::Drive,
                        "sw_neutral" => bus.selector == Selector::Neutral,
                        "sw_reverse" => bus.selector == Selector::Reverse,
                        "sw_door_front" => bus.front_door.wanted_open,
                        "sw_door_rear" => bus.rear_door.wanted_open,
                        "sw_parking" => bus.parking_brake,
                        _ => false,
                    };
                    lit(on)
                }
                // Gauge faces are backlit while the battery is on.
                _ if name.starts_with("dial_") => lit(bus.battery) * 0.3,
                _ => 0.0,
            };
            // The tinted windows would darken the whole view from the seat.
            instance.visible = !(driver && name == "glass");
        }
    }
}
