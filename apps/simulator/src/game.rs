//! The driving session: bus, track and cameras. Needs no window.

use crate::input::Input;
use glam::{Mat4, Vec3};
use omnitransit_core::{
    camera::FlyCamera,
    position::WorldPosition,
    vehicle::{Controls, Gear, Obstacle, Vehicle, VehicleSpec},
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
}

fn start_bus() -> Vehicle {
    Vehicle::new(VehicleSpec::CITY_BUS, WorldPosition::default(), 0.0)
}

impl Game {
    pub fn new(model: &Path) -> Result<Self, Box<dyn Error>> {
        let (mut scene, obstacles) = test_scene::track();
        let first = scene.instances.len();
        scene.load_gltf(model, WorldPosition::default(), 0.0)?;
        let parts = first..scene.instances.len();
        let rest = scene.instances[parts.clone()]
            .iter()
            .map(|i| i.local)
            .collect();
        let mut game = Self {
            scene,
            view: View::Chase,
            bus: start_bus(),
            obstacles,
            parts,
            rest,
            free: FlyCamera {
                position: WorldPosition::new(-18.0, 9.0, 22.0),
                yaw: 0.7,
                pitch: -0.3,
            },
            look: [0.0; 2],
            pending: 0.0,
            bumped: false,
        };
        game.pose();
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
        if input.reset {
            self.bus = start_bus();
            self.bumped = false;
        }
        let driving = self.view != View::Free;
        if driving {
            if input.parking_brake {
                self.bus.parking_brake = !self.bus.parking_brake;
            }
            if input.reverse {
                self.bus.toggle_reverse();
            }
            self.look(
                input.look_for_driving()[0] * dt * 1.8,
                input.look_for_driving()[1] * dt,
            );
        } else {
            self.free
                .look(input.look[0] * dt * 1.6, input.look[1] * dt * 1.2);
            let speed = if input.fast { 40.0 } else { 9.0 };
            self.free.advance(Vec3::from(input.movement), dt * speed);
        }

        self.pending += dt;
        while self.pending >= STEP {
            self.pending -= STEP;
            let mut steer = f64::from(input.steer);
            if input.digital_steer {
                steer /= 1.0 + (self.bus.forward_speed / 11.0).powi(2);
            }
            let controls = if driving {
                Controls {
                    throttle: f64::from(input.throttle),
                    brake: f64::from(input.brake),
                    steer,
                }
            } else {
                // Nobody is at the wheel: hold the brake.
                Controls {
                    brake: 1.0,
                    ..Controls::default()
                }
            };
            let hit = self.bus.step(controls, f64::from(STEP), &self.obstacles);
            if hit {
                self.bumped = true;
            } else if self.bus.forward_speed.abs() > 1.0 {
                self.bumped = false;
            }
        }
        self.pose();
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

    /// Moves the bus model to match the physics.
    fn pose(&mut self) {
        let heading = Mat4::from_rotation_y(-self.bus.heading as f32);
        let steer = Mat4::from_rotation_y(-self.bus.steer_angle as f32);
        let spin = Mat4::from_rotation_x(-self.bus.wheel_angle as f32);
        let driver = self.view == View::Driver;
        for (instance, rest) in self.scene.instances[self.parts.clone()]
            .iter_mut()
            .zip(&self.rest)
        {
            let turn = match instance.name.as_str() {
                "wheel_fl" | "wheel_fr" => steer * spin,
                "wheel_rl" | "wheel_rr" => spin,
                _ => Mat4::IDENTITY,
            };
            instance.position = self.bus.position;
            instance.local = heading * *rest * turn;
            // The tinted windows would darken the whole view from the seat.
            instance.visible = !(driver && instance.name == "glass");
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
                position: self.on_bus(Vec3::new(-0.55, 2.15, -4.7)),
                yaw,
                pitch: self.look[1] - 0.06,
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

    /// One line for the window title.
    pub fn status(&self) -> String {
        let gear = match self.bus.gear {
            Gear::Drive => "D",
            Gear::Reverse => "R",
        };
        let mut text = format!("OmniTransit | {:.0} km/h | {gear}", self.bus.speed_kmh());
        if self.bus.parking_brake {
            text.push_str(" | PARKING BRAKE (Space)");
        }
        if self.bumped {
            text.push_str(" | BUMP");
        }
        if self.view == View::Free {
            text.push_str(" | free camera (C)");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new(&crate::default_model().expect("model in the repository")).expect("loads")
    }

    fn run(game: &mut Game, input: Input, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            game.update(input, 1.0 / 60.0);
        }
    }

    #[test]
    fn drives_off_after_releasing_the_parking_brake() {
        let mut game = game();
        let release = Input {
            parking_brake: true,
            ..Input::default()
        };
        game.update(release, 1.0 / 60.0);
        let throttle = Input {
            throttle: 1.0,
            ..Input::default()
        };
        run(&mut game, throttle, 5.0);
        assert!(game.bus.position.z < -10.0);
        assert!(game.status().contains("km/h | D"));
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
}
