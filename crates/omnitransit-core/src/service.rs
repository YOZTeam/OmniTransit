//! A timetabled trip: passengers waiting at stops, tickets and change, time
//! kept against the schedule, and a report at the end.

use crate::world::World;

/// Seconds for one passenger to get off.
const ALIGHT_TIME: f64 = 0.7;
/// Seconds for a passenger with the exact fare to board.
const BOARD_TIME: f64 = 1.5;
/// Planned average speed between stops in m/s, and time spent at each stop.
const PLANNED_SPEED: f64 = 4.5;
const PLANNED_DWELL: f64 = 30.0;

/// When trips leave the first stop, in minutes after midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timetable {
    pub first: u32,
    pub last: u32,
    pub every: u32,
}

impl Default for Timetable {
    fn default() -> Self {
        Self {
            first: 6 * 60 + 30,
            last: 20 * 60 + 30,
            every: 30,
        }
    }
}

impl Timetable {
    /// The first departure at or after `minute`, wrapping to the next day.
    pub fn departure_from(&self, minute: u32) -> u32 {
        if minute <= self.first {
            return self.first;
        }
        let trips = (minute - self.first).div_ceil(self.every.max(1));
        let departure = self.first + trips * self.every;
        if departure > self.last {
            self.first
        } else {
            departure
        }
    }
}

/// `07:05` from seconds after midnight.
pub fn clock_text(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0) as u32;
    format!("{:02}:{:02}", minutes / 60 % 24, minutes % 60)
}

#[derive(Debug, Clone, Copy)]
pub struct Passenger {
    /// Index of the stop to get off at.
    pub to: usize,
    /// Dirhams handed to the driver.
    pub paid: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    /// Stops on the line.
    pub stops: usize,
    pub carried: u32,
    pub tickets: u32,
    /// Dirhams.
    pub cash: u32,
    pub wrong_change: u32,
    pub left_behind: u32,
    pub missed_stop: u32,
    /// Seconds behind the timetable at each stop passed; negative is early.
    pub delays: Vec<f64>,
}

impl Report {
    /// 0 to 100.
    pub fn score(&self) -> u32 {
        let timing: u32 = self
            .delays
            .iter()
            .enumerate()
            .map(|(i, &d)| {
                // Leaving early strands people; arriving early at the end is fine.
                if d < -30.0 {
                    if i + 1 < self.stops { 5 } else { 0 }
                } else {
                    // Three points for each whole minute beyond the first.
                    3 * ((d / 60.0).floor() as i64 - 1).max(0) as u32
                }
            })
            .sum();
        let lost = timing + 3 * self.wrong_change + 4 * self.left_behind + 5 * self.missed_stop;
        100u32.saturating_sub(lost)
    }
}

pub struct Service {
    pub fare: u32,
    /// Seconds after midnight.
    pub clock: f64,
    /// Scheduled time at each stop, seconds after midnight.
    pub schedule: Vec<f64>,
    pub waiting: Vec<Vec<Passenger>>,
    pub aboard: Vec<Passenger>,
    /// Change counted out so far for the passenger at the door.
    pub change: u32,
    pub report: Report,
    pub finished: bool,
    /// Stops already left.
    departed: usize,
    timer: f64,
}

/// A small repeatable random number generator.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % sides.max(1)
    }
}

impl Service {
    /// The trip leaving the first stop at `departure` minutes after midnight.
    pub fn new(world: &World, departure: u32) -> Self {
        let start = f64::from(departure) * 60.0;
        let distances = world.stop_distances();
        let schedule = distances
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let ride = (d - distances[0]) / PLANNED_SPEED + PLANNED_DWELL * i as f64;
                // Timetables are printed to the minute.
                start + (ride / 60.0).round() * 60.0
            })
            .collect();
        let count = world.stops.len();
        let mut dice = Dice(u64::from(departure) + 907);
        let rush = matches!(departure / 60, 7 | 8 | 12 | 17 | 18);
        let waiting = world
            .stops
            .iter()
            .enumerate()
            .map(|(i, stop)| {
                if i + 1 >= count {
                    return Vec::new();
                }
                let mut people = 1 + dice.roll(3);
                if stop.name.contains("Gare") {
                    people += 2;
                }
                if rush {
                    people += 2;
                }
                (0..people)
                    .map(|_| {
                        let to = i + 1 + dice.roll((count - i - 1) as u64) as usize;
                        let extra = [0, 0, 0, 1, 5, 6, 15][dice.roll(7) as usize];
                        Passenger {
                            to,
                            paid: world.fare + extra,
                        }
                    })
                    .collect()
            })
            .collect();
        Self {
            fare: world.fare,
            // The driver has two minutes to get the bus ready.
            clock: start - 120.0,
            schedule,
            waiting,
            aboard: Vec::new(),
            change: 0,
            report: Report {
                stops: count,
                ..Report::default()
            },
            finished: false,
            departed: 0,
            timer: 0.0,
        }
    }

    /// How many aboard want to get off at `stop`.
    pub fn leaving_at(&self, stop: usize) -> usize {
        self.aboard.iter().filter(|p| p.to <= stop).count()
    }

    /// Someone standing at the front door who is owed change.
    pub fn customer(&self, at: Option<usize>, front_open: bool) -> Option<Passenger> {
        let stop = at.filter(|_| front_open && !self.finished)?;
        let first = *self.waiting.get(stop)?.first()?;
        (self.leaving_at(stop) == 0 && first.paid > self.fare).then_some(first)
    }

    /// Counts coins into the driver's hand.
    pub fn count_out(&mut self, dirhams: u32) {
        self.change = (self.change + dirhams).min(99);
    }

    pub fn clear_change(&mut self) {
        self.change = 0;
    }

    /// Hands the change over. `false` if it is the wrong amount.
    pub fn give_change(&mut self, at: Option<usize>, front_open: bool) -> bool {
        let Some(passenger) = self.customer(at, front_open) else {
            return true;
        };
        let right = passenger.paid - self.fare == self.change;
        self.change = 0;
        if right {
            self.board(at.unwrap_or_default());
        } else {
            self.report.wrong_change += 1;
        }
        right
    }

    fn board(&mut self, stop: usize) {
        let passenger = self.waiting[stop].remove(0);
        self.aboard.push(passenger);
        self.report.carried += 1;
        self.report.tickets += 1;
        self.report.cash += self.fare;
        self.timer = 0.0;
    }

    /// Advances the trip. `next` is the stop the bus is driving to (or standing
    /// at), `at` is set while it stands at that stop.
    pub fn step(&mut self, dt: f64, next: usize, at: Option<usize>, front: bool, rear: bool) {
        self.clock += dt;
        if self.finished {
            return;
        }
        while self.departed < next.min(self.schedule.len()) {
            let stop = self.departed;
            self.report.delays.push(self.clock - self.schedule[stop]);
            self.report.left_behind += self.waiting[stop].len() as u32;
            self.waiting[stop].clear();
            for passenger in &mut self.aboard {
                if passenger.to == stop {
                    passenger.to += 1;
                    self.report.missed_stop += 1;
                }
            }
            self.departed += 1;
            self.change = 0;
        }
        let Some(stop) = at.filter(|_| front || rear) else {
            self.timer = 0.0;
            return;
        };
        self.timer += dt;
        if self.leaving_at(stop) > 0 {
            // Two open doors empty the bus twice as fast.
            let each = if front && rear {
                ALIGHT_TIME / 2.0
            } else {
                ALIGHT_TIME
            };
            if self.timer >= each
                && let Some(i) = self.aboard.iter().position(|p| p.to <= stop)
            {
                self.aboard.remove(i);
                self.timer = 0.0;
            }
        } else if front
            && self.waiting[stop]
                .first()
                .is_some_and(|p| p.paid == self.fare)
            && self.timer >= BOARD_TIME
        {
            self.board(stop);
        }
        let last = self.schedule.len() - 1;
        if stop == last && self.aboard.is_empty() {
            self.report.delays.push(self.clock - self.schedule[last]);
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::default();
        world
            .read("route 0,0 0,-600\nstop 0 0 0 A\nstop 0 -300 0 Gare\nstop 0 -600 0 C")
            .unwrap();
        world
    }

    #[test]
    fn picks_departures_from_the_timetable() {
        let timetable = Timetable::default();
        assert_eq!(timetable.departure_from(0), 390);
        assert_eq!(timetable.departure_from(391), 420);
        assert_eq!(timetable.departure_from(1231), 390);
        assert_eq!(clock_text(25_500.0), "07:05");
    }

    #[test]
    fn a_perfect_trip_scores_full_marks() {
        let mut trip = Service::new(&world(), 390);
        let total: usize = trip.waiting.iter().map(Vec::len).sum();
        for stop in 0..3 {
            // Wait for the timetable, then serve the stop.
            trip.clock = trip.schedule[stop] - 1.0;
            for _ in 0..600 {
                trip.step(0.1, stop, Some(stop), true, true);
                if let Some(customer) = trip.customer(Some(stop), true) {
                    trip.count_out(customer.paid - trip.fare);
                    assert!(trip.give_change(Some(stop), true));
                }
                if trip.finished || (stop < 2 && trip.waiting[stop].is_empty()) {
                    break;
                }
            }
        }
        assert!(trip.finished);
        assert_eq!(trip.report.carried as usize, total);
        assert_eq!(trip.report.cash, 5 * trip.report.tickets);
        assert_eq!(trip.report.score(), 100, "{:?}", trip.report);
    }

    #[test]
    fn mistakes_cost_points() {
        let mut trip = Service::new(&world(), 390);
        trip.waiting[0] = vec![Passenger { to: 1, paid: 20 }];
        trip.count_out(10);
        assert!(!trip.give_change(Some(0), true));
        // Drive past everyone.
        trip.step(1.0, 2, None, false, false);
        assert!(trip.report.left_behind >= 1);
        assert!(trip.report.score() < 97);
    }
}
