//! The driving session: bus, track and cameras. Needs no window.

use crate::input::Input;
use glam::{Mat4, Vec3};
mod cab;
mod town;
mod trip;

use omnitransit_core::{
    bus::{Action, Bus, Indicator, Selector},
    camera::FlyCamera,
    position::WorldPosition,
    vehicle::{Obstacle, Vehicle, VehicleSpec},
    world::World,
};
use omnitransit_render::{scene::Scene, test_scene};
use std::{error::Error, ops::Range, path::Path};

/// Physics step in seconds.
const STEP: f32 = 1.0 / 120.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Chase,
    Driver,
    Free,
}

pub struct Game {
    pub scene: Scene,
    pub view: View,
    bus: Vehicle,
    pub systems: Bus,
    /// Why the last switch did nothing, and for how much longer to say so.
    message: (&'static str, f32),
    /// The switch under the mouse.
    hover: Option<Action>,
    obstacles: Vec<Obstacle>,
    /// The scene instances that make up the bus, and their resting transforms.
    parts: Range<usize>,
    rest: Vec<Mat4>,
    free: FlyCamera,
    /// Head or chase camera turn and tilt, relative to the bus.
    look: [f32; 2],
    /// Time not yet simulated.
    pending: f32,
    bumped: bool,
    start: (WorldPosition, f64),
    town: Option<town::Town>,
    trip: Option<trip::Trip>,
}

fn start_bus((position, heading): (WorldPosition, f64)) -> Vehicle {
    Vehicle::new(VehicleSpec::CITY_BUS, position, heading)
}

impl Game {
    /// Drives in the town of `map`, or on the test track without one.
    pub fn new(model: &Path, map: Option<World>, departure: u32) -> Result<Self, Box<dyn Error>> {
        let (mut scene, mut obstacles, mut start) = match map {
            None => {
                let (scene, obstacles) = test_scene::track();
                (scene, obstacles, (WorldPosition::default(), 0.0))
            }
            Some(_) => (
                Scene::default(),
                Vec::new(),
                (WorldPosition::default(), 0.0),
            ),
        };
        let mut trip = None;
        let town = map.map(|world| {
            obstacles = world.walls();
            trip = Some(trip::Trip::new(&world, &mut scene, departure));
            let town = town::Town::new(world, &mut scene);
            start = town.start();
            town
        });
        let first = scene.instances.len();
        scene.load_gltf(model, WorldPosition::default(), 0.0)?;
        let parts = first..scene.instances.len();
        let rest = scene.instances[parts.clone()]
            .iter()
            .map(|i| i.local)
            .collect();
        let mut free = FlyCamera {
            position: WorldPosition::new(-18.0, 9.0, 22.0),
            yaw: 0.7,
            pitch: -0.3,
        };
        free.position.x += start.0.x;
        free.position.z += start.0.z;
        let mut game = Self {
            scene,
            view: View::Chase,
            bus: start_bus(start),
            systems: Bus::cold(),
            message: ("", 0.0),
            hover: None,
            obstacles,
            parts,
            rest,
            free,
            look: [0.0; 2],
            pending: 0.0,
            bumped: false,
            start,
            town,
            trip,
        };
        game.pose();
        game.follow_town();
        Ok(game)
    }

    pub fn update(&mut self, input: Input, dt: f32) {
        if input.next_view {
            self.view = match self.view {
                View::Chase => View::Driver,
                View::Driver => View::Free,
                View::Free => View::Chase,
            };
            self.look = [0.0; 2];
        }
        if input.toggle_guide
            && let Some(town) = &mut self.town
        {
            town.guide = !town.guide;
        }
        if input.reset {
            self.new_trip();
            self.bus = start_bus(self.start);
            if let Some(town) = &mut self.town {
                town.restart();
            }
            self.systems = Bus::cold();
            self.bumped = false;
        }
        let driving = self.view != View::Free;
        if driving {
            let selling = self.selling();
            for &action in &input.actions {
                // While selling, the d-pad counts out change instead.
                if selling && input.from_pad.contains(&action) {
                    continue;
                }
                self.operate(action);
            }
            if input.power {
                self.operate(if self.systems.battery {
                    Action::Engine
                } else {
                    Action::Battery
                });
            }
            if input.cycle_gear {
                self.operate(match self.systems.selector {
                    Selector::Neutral => Action::Drive,
                    Selector::Drive => Action::Reverse,
                    Selector::Reverse => Action::Neutral,
                });
            }
            self.look(
                input.look_for_driving()[0] * dt * 1.8,
                input.look_for_driving()[1] * dt,
            );
        } else {
            self.free
                .look(input.look[0] * dt * 1.6, input.look[1] * dt * 1.2);
            let speed = if input.fast { 120.0 } else { 9.0 };
            self.free.advance(Vec3::from(input.movement), dt * speed);
        }

        self.pending += dt;
        while self.pending >= STEP {
            self.pending -= STEP;
            let mut steer = f64::from(input.steer);
            if input.digital_steer {
                steer /= 1.0 + (self.bus.forward_speed / 11.0).powi(2);
            }
            // Nobody at the wheel in free view: hold the brake.
            let (throttle, brake) = if driving {
                (f64::from(input.throttle), f64::from(input.brake))
            } else {
                (0.0, 1.0)
            };
            let speed = self.bus.forward_speed;
            let forces = self.systems.step(speed, throttle, brake, f64::from(STEP));
            let hit = self
                .bus
                .step(forces, steer, f64::from(STEP), &self.obstacles);
            if hit {
                self.bumped = true;
            } else if self.bus.forward_speed.abs() > 1.0 {
                self.bumped = false;
            }
        }
        self.message.1 = (self.message.1 - dt).max(0.0);
        self.pose();
        self.follow_town();
        self.run_trip(&input, dt);
    }

    /// Operates a switch, from a key, a button or a click.
    pub fn operate(&mut self, action: Action) {
        if let Err(why) = self.systems.apply(action, self.bus.forward_speed) {
            self.message = (why, 3.0);
        } else {
            self.message.1 = 0.0;
        }
    }

    /// Turns the camera of the current view.
    pub fn look(&mut self, turn: f32, tilt: f32) {
        if self.view == View::Free {
            self.free.look(turn, tilt);
        } else {
            self.look[0] += turn;
            self.look[1] = (self.look[1] + tilt).clamp(-0.7, 0.7);
        }
    }

    /// A point given in the bus's own coordinates (nose towards -z).
    fn on_bus(&self, local: Vec3) -> WorldPosition {
        let offset = Mat4::from_rotation_y(-self.bus.heading as f32).transform_point3(local);
        WorldPosition::new(
            self.bus.position.x + f64::from(offset.x),
            self.bus.position.y + f64::from(offset.y),
            self.bus.position.z + f64::from(offset.z),
        )
    }

    pub fn camera(&self) -> FlyCamera {
        let yaw = self.bus.heading as f32 + self.look[0];
        match self.view {
            View::Free => self.free,
            View::Driver => FlyCamera {
                position: self.on_bus(cab::EYE),
                yaw,
                pitch: self.look[1] - 0.36,
            },
            View::Chase => {
                let mut camera = FlyCamera {
                    position: self.on_bus(Vec3::ZERO),
                    yaw,
                    pitch: (self.look[1] - 0.24).clamp(-1.2, 0.2),
                };
                let back = camera.forward() * -17.0;
                camera.position.x += f64::from(back.x);
                camera.position.y = (camera.position.y + f64::from(back.y) + 1.8).max(0.8);
                camera.position.z += f64::from(back.z);
                camera
            }
        }
    }

    /// What to do next to get the bus moving.
    fn hint(&self) -> Option<&'static str> {
        let bus = &self.systems;
        Some(if !bus.battery {
            "Battery: B"
        } else if !bus.engine {
            "Engine: I"
        } else if bus.doors_open() && self.trip.is_some() && self.standing_at().is_some() {
            return None;
        } else if bus.doors_open() {
            "Close the doors: O / P"
        } else if bus.air < omnitransit_core::bus::SPRING_PRESSURE {
            "Wait for air pressure"
        } else if bus.selector == Selector::Neutral {
            "Drive: F"
        } else if bus.parking_brake {
            "Release the parking brake: Space"
        } else {
            return None;
        })
    }

    /// One line for the window title.
    pub fn status(&self) -> String {
        let bus = &self.systems;
        let gear = match bus.selector {
            Selector::Drive => format!("D{}", bus.gear),
            Selector::Neutral => "N".into(),
            Selector::Reverse => "R".into(),
        };
        let mut parts = vec![format!("{:.0} km/h", self.bus.speed_kmh())];
        parts.extend(self.next_stop());
        parts.extend([
            gear,
            format!("{:.0} rpm", bus.rpm),
            format!("air {:.1} bar", bus.air),
        ]);
        if let Some(action) = self.hover {
            parts.push(format!("> {}", cab::name(action)));
        }
        if self.message.1 > 0.0 {
            parts.push(self.message.0.into());
        } else if let Some(hint) = self.hint() {
            parts.push(hint.into());
        }
        match bus.indicator {
            _ if bus.hazards => parts.push("HAZARDS".into()),
            Indicator::Left => parts.push("< LEFT".into()),
            Indicator::Right => parts.push("RIGHT >".into()),
            Indicator::Off => {}
        }
        if self.bumped {
            parts.push("BUMP".into());
        }
        if self.view == View::Free {
            parts.push("free camera (C)".into());
        }
        if self.town.is_some() {
            parts.push("map © OpenStreetMap contributors".into());
        }
        parts.join(" | ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let model = crate::default_model().expect("model in the repository");
        Game::new(&model, None, 390).expect("loads")
    }

    fn run(game: &mut Game, input: Input, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            game.update(input.clone(), 1.0 / 60.0);
        }
    }

    fn press(actions: &[Action]) -> Input {
        Input {
            actions: actions.to_vec(),
            ..Input::default()
        }
    }

    #[test]
    fn drives_off_after_the_start_up_routine() {
        let mut game = game();
        game.update(press(&[Action::Battery, Action::Engine]), 1.0 / 60.0);
        run(&mut game, Input::default(), 20.0);
        game.update(press(&[Action::Drive, Action::ParkingBrake]), 1.0 / 60.0);
        let throttle = Input {
            throttle: 1.0,
            ..Input::default()
        };
        run(&mut game, throttle, 8.0);
        assert!(game.bus.position.z < -10.0, "{}", game.status());
        assert!(game.systems.gear > 1);
    }

    #[test]
    fn a_refused_switch_says_why() {
        let mut game = game();
        game.operate(Action::Engine);
        assert!(game.status().contains("battery"));
    }

    #[test]
    fn every_switch_in_the_cab_can_be_clicked() {
        let mut game = game();
        game.view = View::Driver;
        game.update(Input::default(), 1.0 / 60.0);
        let camera = game.camera();
        for (node, action) in cab::SWITCHES {
            let instance = game
                .scene
                .instances
                .iter()
                .find(|i| i.name == node)
                .unwrap_or_else(|| panic!("{node} is missing from the model"));
            let centre = instance.local.transform_point3(Vec3::ZERO)
                + Vec3::from(instance.position.relative_to(camera.position));
            let [x, y] = cab::project(&camera, centre, 16.0 / 9.0);
            assert!(x.abs() < 1.0 && y.abs() < 1.0, "{node} is off screen");
            assert_eq!(game.pick([x, y], 16.0 / 9.0), Some(action), "{node}");
        }
    }

    #[test]
    fn the_track_does_not_start_inside_an_obstacle() {
        let game = game();
        assert!(!game.obstacles.iter().any(|o| game.bus.overlaps(o)));
    }

    #[test]
    fn the_model_has_four_wheels() {
        let game = game();
        let names: std::collections::HashSet<_> = game.scene.instances[game.parts.clone()]
            .iter()
            .filter(|i| i.name.starts_with("wheel_"))
            .map(|i| i.name.as_str())
            .collect();
        assert_eq!(names.len(), 4);
    }

    #[test]
    fn an_autopilot_can_drive_the_whole_line() {
        let model = crate::default_model().expect("model in the repository");
        let map = crate::default_asset("assets/maps/mohammedia.omap").expect("map");
        let world = crate::load_map(&map).expect("map loads");
        let mut game = Game::new(&model, Some(world), 420).expect("loads");
        let score = game.autopilot_to_the_end().expect("finishes the trip");
        assert!(score > 90, "{score} {:?}", game.finished_report());
    }
}
