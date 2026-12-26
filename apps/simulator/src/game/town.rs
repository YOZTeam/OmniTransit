//! The town around the bus: which tiles to draw and which stop comes next.

use super::Game;
use omnitransit_core::{position::WorldPosition, world::World};
use omnitransit_render::{
    city::{self, Tile},
    scene::Scene,
};

/// Tiles further than this from the camera are not drawn.
const DRAW_DISTANCE: f64 = 900.0;
/// Close enough to a stop to count as being at it, along the route.
const AT_STOP: f64 = 12.0;

pub struct Town {
    pub(super) world: World,
    tiles: Vec<Tile>,
    stop_distances: Vec<f64>,
    /// Metres of the route behind the bus.
    progress: f64,
    off_route: bool,
    next: usize,
    pub guide: bool,
}

impl Town {
    pub fn new(world: World, scene: &mut Scene) -> Self {
        let tiles = city::build(&world, scene);
        let stop_distances = world.stop_distances();
        Self {
            world,
            tiles,
            stop_distances,
            progress: 0.0,
            off_route: false,
            next: 0,
            guide: true,
        }
    }

    /// Where the bus begins: at the first stop, facing along the line.
    pub fn start(&self) -> (WorldPosition, f64) {
        let first = &self.world.stops[0];
        let position = WorldPosition::new(first.position.0, 0.0, first.position.1);
        (position, first.heading)
    }

    pub fn restart(&mut self) {
        self.progress = 0.0;
        self.next = 0;
        self.off_route = false;
    }
}

impl Game {
    /// The stop being driven to, and the metres left to it.
    pub(super) fn stop_ahead(&self) -> Option<(usize, f64)> {
        let town = self.town.as_ref()?;
        Some((town.next, town.stop_distances[town.next] - town.progress))
    }

    /// The stop the bus is standing at, if it is.
    pub(super) fn standing_at(&self) -> Option<usize> {
        let (stop, left) = self.stop_ahead()?;
        let town = self.town.as_ref()?;
        (!town.off_route && left.abs() <= AT_STOP && self.bus.forward_speed.abs() < 0.3)
            .then_some(stop)
    }

    pub(super) fn follow_town(&mut self) {
        let camera = self.camera().position;
        let Some(town) = &mut self.town else { return };
        let at = (self.bus.position.x, self.bus.position.z);
        let (along, off) = town.world.progress(at, town.progress);
        town.off_route = off > 25.0;
        if !town.off_route {
            town.progress = along;
        }
        while town.next + 1 < town.stop_distances.len()
            && town.progress > town.stop_distances[town.next] + AT_STOP
        {
            town.next += 1;
        }
        for tile in &town.tiles {
            let distance = (tile.centre.0 - camera.x).hypot(tile.centre.1 - camera.z);
            self.scene.instances[tile.instance].visible =
                distance < DRAW_DISTANCE && (town.guide || !tile.guide);
        }
    }

    /// For the title: the next stop and how far it is.
    pub(super) fn next_stop(&self) -> Option<String> {
        let town = self.town.as_ref()?;
        if town.off_route {
            return Some("Off route (Backspace restarts)".into());
        }
        let stop = &town.world.stops[town.next];
        let left = town.stop_distances[town.next] - town.progress;
        Some(if left > AT_STOP {
            format!("Next: {} {left:.0} m", stop.name)
        } else if town.next + 1 == town.world.stops.len() {
            format!("End of the test line: {}", stop.name)
        } else {
            format!("At {}", stop.name)
        })
    }
}

#[cfg(test)]
impl Game {
    /// Drives the whole trip, serving every stop and failing on the first
    /// collision. Returns the score.
    pub fn autopilot_to_the_end(&mut self) -> Result<u32, String> {
        use crate::input::Input;
        use omnitransit_core::{bus::Action, vehicle::Forces};
        const DT: f64 = 1.0 / 60.0;
        for action in [Action::Battery, Action::Engine] {
            self.operate(action);
        }
        for _ in 0..1800 {
            self.systems.step(0.0, 0.0, 0.0, DT);
        }
        self.operate(Action::Drive);
        self.operate(Action::ParkingBrake);
        for _ in 0..60 * 1800 {
            self.follow_town();
            if let Some(report) = self.finished_report() {
                return Ok(report.score());
            }
            let (stop, left) = self.stop_ahead().ok_or("no town")?;
            let busy = self.work_at(stop);
            let speed = self.bus.forward_speed;
            // Serve the stop: halt, open up, sell, close, leave.
            let halt = busy && left < 3.0;
            if halt && speed < 0.05 {
                let at = Some(stop);
                if !self.systems.front_door.wanted_open {
                    self.operate(Action::DoorFront);
                }
                if let Some(trip) = &mut self.trip
                    && let Some(customer) = trip.service.customer(at, true)
                {
                    trip.service.count_out(customer.paid - trip.service.fare);
                    trip.service.give_change(at, true);
                }
            } else if !busy && self.systems.front_door.wanted_open {
                self.operate(Action::DoorFront);
            }
            let limit = if busy {
                (1.2 * (left - 2.0).max(0.0)).sqrt().min(4.0)
            } else {
                4.0
            };
            let town = self.town.as_ref().ok_or("no town")?;
            let target = town.world.along(town.progress + 6.0);
            let (dx, dz) = (
                target.0 - self.bus.position.x,
                target.1 - self.bus.position.z,
            );
            let error = dx.atan2(-dz) - self.bus.heading;
            let error = error.sin().atan2(error.cos());
            let throttle = if !halt && speed < limit - 0.5 {
                0.5
            } else {
                0.0
            };
            let brake = if halt {
                1.0
            } else if speed > limit + 0.3 {
                0.4
            } else {
                0.0
            };
            let Forces { drive, brake } = self.systems.step(speed, throttle, brake, DT);
            self.run_trip(&Input::default(), DT as f32);
            let steer = (error * 2.0).clamp(-1.0, 1.0);
            if self
                .bus
                .step(Forces { drive, brake }, steer, DT, &self.obstacles)
            {
                return Err(format!(
                    "hit something at {:.0},{:.0}",
                    self.bus.position.x, self.bus.position.z
                ));
            }
        }
        let town = self.town.as_ref().ok_or("no town")?;
        Err(format!("stuck {:.0} m along", town.progress))
    }
}
