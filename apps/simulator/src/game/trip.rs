//! The bus driver's job: people at the stops, tickets, the timetable and the
//! panels that show them.

use super::Game;
use crate::input::Input;
use glam::{Mat4, Vec3};
use omnitransit_core::{
    position::WorldPosition,
    service::{Report, Service, clock_text},
    world::World,
};
use omnitransit_render::{
    hud::{Corner, Panel},
    scene::{Material, Scene},
    test_scene,
};

pub struct Trip {
    pub service: Service,
    departure: u32,
    /// The scene instances of the people waiting at each stop.
    people: Vec<Vec<[usize; 2]>>,
    wrong: f32,
}

/// Puts a row of simple figures beside each stop.
fn people(world: &World, service: &Service, scene: &mut Scene) -> Vec<Vec<[usize; 2]>> {
    let mut block = |rgb| {
        let material = scene.add_material(Material::plain(rgb, 0.9));
        scene.add_mesh(test_scene::cube(material))
    };
    let clothes = [
        block([0.35, 0.05, 0.04]),
        block([0.03, 0.08, 0.30]),
        block([0.04, 0.20, 0.10]),
        block([0.05, 0.05, 0.06]),
    ];
    let skin = block([0.45, 0.25, 0.14]);
    world
        .stops
        .iter()
        .zip(&service.waiting)
        .map(|(stop, waiting)| {
            let (sin, cos) = stop.heading.sin_cos();
            // Twelve places, more than ever wait at once.
            (0..12.min(waiting.len().max(8)))
                .map(|i| {
                    let along = 0.3 - i as f64 * 0.65;
                    let side = 4.7 + (i % 3) as f64 * 0.35;
                    let x = stop.position.0 + cos * side + sin * along;
                    let z = stop.position.1 + sin * side - cos * along;
                    let mut place = |mesh, y: f64, size: Vec3| {
                        scene.place(mesh, WorldPosition::new(x, y, z), Mat4::from_scale(size));
                        scene.instances.len() - 1
                    };
                    [
                        place(clothes[i % 4], 0.72, Vec3::new(0.38, 1.44, 0.28)),
                        place(skin, 1.60, Vec3::splat(0.27)),
                    ]
                })
                .collect()
        })
        .collect()
}

impl Trip {
    pub fn new(world: &World, scene: &mut Scene, departure: u32) -> Self {
        let service = Service::new(world, departure);
        let people = people(world, &service, scene);
        scene.clock = Some(service.clock);
        Self {
            service,
            departure,
            people,
            wrong: 0.0,
        }
    }
}

impl Game {
    /// Whether someone at the door is waiting for change.
    pub(super) fn selling(&self) -> bool {
        let at = self.standing_at();
        let open = self.systems.front_door.position >= 1.0;
        self.trip
            .as_ref()
            .is_some_and(|t| t.service.customer(at, open).is_some())
    }

    pub(super) fn run_trip(&mut self, input: &Input, dt: f32) {
        let at = self.standing_at();
        let next = self.stop_ahead().map_or(0, |s| s.0);
        let front = self.systems.front_door.position >= 1.0;
        let rear = self.systems.rear_door.position >= 1.0;
        let Some(trip) = &mut self.trip else { return };
        trip.wrong = (trip.wrong - dt).max(0.0);
        if trip.service.customer(at, front).is_some() {
            if input.clear {
                trip.service.clear_change();
            }
            trip.service.count_out(input.coins);
            if input.give && !trip.service.give_change(at, front) {
                trip.wrong = 3.0;
            }
        }
        trip.service.step(f64::from(dt), next, at, front, rear);
        self.scene.clock = Some(trip.service.clock);
        for (people, waiting) in trip.people.iter().zip(&trip.service.waiting) {
            for (i, parts) in people.iter().enumerate() {
                for &part in parts {
                    self.scene.instances[part].visible = i < waiting.len();
                }
            }
        }
    }

    /// Restarts this trip, or moves on to the next one once it is finished.
    pub(super) fn new_trip(&mut self) {
        let (Some(trip), Some(town)) = (&mut self.trip, &self.town) else {
            return;
        };
        if trip.service.finished {
            trip.departure = town.world.timetable.departure_from(trip.departure + 1);
        }
        trip.service = Service::new(&town.world, trip.departure);
        trip.wrong = 0.0;
    }

    /// Whether anyone still has to get on or off at `stop`.
    #[cfg(test)]
    pub(super) fn work_at(&self, stop: usize) -> bool {
        self.trip.as_ref().is_some_and(|t| {
            let last = stop + 1 == t.service.schedule.len();
            last || !t.service.waiting[stop].is_empty()
                || t.service.leaving_at(stop) > 0
                // Do not leave before the timetable says so.
                || t.service.clock < t.service.schedule[stop]
        })
    }

    #[cfg(test)]
    pub(super) fn finished_report(&self) -> Option<Report> {
        let trip = self.trip.as_ref()?;
        trip.service.finished.then(|| trip.service.report.clone())
    }

    /// The text panels for this frame.
    pub fn panels(&self) -> Vec<Panel> {
        let (Some(trip), Some(town), Some((next, left))) =
            (&self.trip, &self.town, self.stop_ahead())
        else {
            return Vec::new();
        };
        let service = &trip.service;
        if service.finished {
            return vec![Panel {
                corner: Corner::Centre,
                lines: report_lines(&service.report),
            }];
        }
        let stop = &town.world.stops[next];
        let due = service.schedule[next];
        let late = service.clock - due;
        let status = if late > 60.0 {
            format!("{:.0} MIN LATE", (late / 60.0).floor())
        } else {
            "ON TIME".into()
        };
        let mut panels = vec![Panel {
            corner: Corner::TopLeft,
            lines: vec![
                format!("{}  L907  {status}", clock_text(service.clock)),
                format!("STOP: {}", stop.name.replace(" (Mohammedia)", "")),
                format!("{:.0} M  DUE {}", left.max(0.0), clock_text(due)),
            ],
        }];
        panels.push(Panel {
            corner: Corner::TopRight,
            lines: vec![
                format!("WAITING {}", service.waiting[next].len()),
                format!("ABOARD  {}", service.aboard.len()),
                format!("OFF HERE {}", service.leaving_at(next)),
                format!("CASH {} DH", service.report.cash),
            ],
        });

        let at = self.standing_at();
        let front = self.systems.front_door.position >= 1.0;
        let open = self.systems.doors_open();
        let waiting = service.waiting[next].len();
        let leaving = service.leaving_at(next);
        let message = if let Some(customer) = service.customer(at, front) {
            let mut lines = vec![
                format!("FARE {} DH   GIVEN {} DH", service.fare, customer.paid),
                format!("YOUR CHANGE: {} DH", service.change),
                "1 = +1   2 = +5   3 = +10".into(),
                "ENTER = GIVE   0 = CLEAR".into(),
            ];
            if trip.wrong > 0.0 {
                lines.push("WRONG CHANGE, COUNT AGAIN".into());
            }
            lines
        } else if at.is_some() && !open && (waiting > 0 || leaving > 0) {
            vec!["OPEN THE FRONT DOOR (O)".into()]
        } else if at.is_some() && open && waiting == 0 && leaving == 0 {
            if service.clock < due {
                vec![format!("WAIT UNTIL {}", clock_text(due))]
            } else {
                vec!["CLOSE THE DOORS".into()]
            }
        } else {
            Vec::new()
        };
        panels.push(Panel {
            corner: Corner::Centre,
            lines: message,
        });
        panels
    }
}

fn report_lines(report: &Report) -> Vec<String> {
    let last = report.delays.last().copied().unwrap_or(0.0);
    vec![
        "END OF TRIP".into(),
        String::new(),
        format!("PASSENGERS     {}", report.carried),
        format!("TICKETS        {}", report.tickets),
        format!("CASH           {} DH", report.cash),
        format!("ARRIVAL        {:+.0} MIN", last / 60.0),
        format!("WRONG CHANGE   {}", report.wrong_change),
        format!("LEFT BEHIND    {}", report.left_behind),
        format!("MISSED STOPS   {}", report.missed_stop),
        String::new(),
        format!("SCORE          {} / 100", report.score()),
        String::new(),
        "BACKSPACE: NEXT TRIP".into(),
    ]
}
