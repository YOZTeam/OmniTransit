//! A map: streets, buildings, stops and the line driven on it.
//!
//! The format is one command per line, so maps can be generated from real data
//! and then edited by hand. Positions are `x,z` in metres: x east, z south.

use crate::{service::Timetable, street, vehicle::Obstacle};

pub type Point = (f64, f64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoadKind {
    Major,
    Minor,
    Service,
    Foot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AreaKind {
    Park,
    Water,
}

#[derive(Debug, Clone)]
pub struct Road {
    pub kind: RoadKind,
    pub width: f64,
    pub oneway: bool,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone)]
pub struct Building {
    pub height: f64,
    /// Corners of the footprint, without repeating the first.
    pub corners: Vec<Point>,
}

#[derive(Debug, Clone)]
pub struct Stop {
    pub name: String,
    pub position: Point,
    /// Direction of travel, radians clockwise from north.
    pub heading: f64,
}

#[derive(Debug)]
pub struct World {
    /// Dirhams.
    pub fare: u32,
    pub timetable: Timetable,
    /// West, north, east, south.
    pub bounds: [f64; 4],
    pub roads: Vec<Road>,
    pub rails: Vec<Vec<Point>>,
    pub areas: Vec<(AreaKind, Vec<Point>)>,
    pub buildings: Vec<Building>,
    /// The lane the bus follows, from the first stop to the last.
    pub route: Vec<Point>,
    pub stops: Vec<Stop>,
}

impl Default for World {
    fn default() -> Self {
        Self {
            fare: 5,
            timetable: Timetable::default(),
            bounds: [0.0; 4],
            roads: Vec::new(),
            rails: Vec::new(),
            areas: Vec::new(),
            buildings: Vec::new(),
            route: Vec::new(),
            stops: Vec::new(),
        }
    }
}

/// Minutes after midnight from `HH:MM`.
pub fn time_of_day(word: Option<&str>) -> Result<u32, String> {
    word.and_then(|w| w.split_once(':'))
        .and_then(|(h, m)| Some((h.parse::<u32>().ok()?, m.parse::<u32>().ok()?)))
        .filter(|&(h, m)| h < 24 && m < 60)
        .map(|(h, m)| h * 60 + m)
        .ok_or_else(|| "expected a time as HH:MM".to_string())
}

fn number(word: Option<&str>) -> Result<f64, String> {
    word.and_then(|w| w.parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .ok_or_else(|| "expected a number".to_string())
}

fn points<'a>(words: impl Iterator<Item = &'a str>, least: usize) -> Result<Vec<Point>, String> {
    let points = words
        .map(|word| {
            let (x, z) = word.split_once(',').ok_or("expected x,z")?;
            Ok((number(Some(x))?, number(Some(z))?))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if points.len() < least {
        return Err(format!("expected at least {least} points"));
    }
    Ok(points)
}

impl World {
    /// Reads map commands into this world. Call again to apply an edits file.
    pub fn read(&mut self, text: &str) -> Result<(), String> {
        for (index, line) in text.lines().enumerate() {
            self.command(line)
                .map_err(|why| format!("line {}: {why}", index + 1))?;
        }
        Ok(())
    }

    fn command(&mut self, line: &str) -> Result<(), String> {
        let mut words = line.split_whitespace();
        match words.next() {
            None => {}
            Some(comment) if comment.starts_with('#') => {}
            Some("bounds") => {
                for value in &mut self.bounds {
                    *value = number(words.next())?;
                }
            }
            Some("road") => {
                let kind = match words.next() {
                    Some("major") => RoadKind::Major,
                    Some("minor") => RoadKind::Minor,
                    Some("service") => RoadKind::Service,
                    Some("foot") => RoadKind::Foot,
                    _ => return Err("unknown road kind".into()),
                };
                let width = number(words.next())?;
                let oneway = number(words.next())? != 0.0;
                let points = points(words, 2)?;
                self.roads.push(Road {
                    kind,
                    width,
                    oneway,
                    points,
                });
            }
            Some("rail") => self.rails.push(points(words, 2)?),
            Some("area") => {
                let kind = match words.next() {
                    Some("park") => AreaKind::Park,
                    Some("water") => AreaKind::Water,
                    _ => return Err("unknown area kind".into()),
                };
                self.areas.push((kind, points(words, 3)?));
            }
            Some("building") => {
                let height = number(words.next())?;
                let corners = points(words, 3)?;
                self.buildings.push(Building { height, corners });
            }
            Some("clear") => {
                let (x, z) = (number(words.next())?, number(words.next())?);
                let radius = number(words.next())?;
                self.buildings
                    .retain(|b| !b.corners.iter().any(|c| (c.0 - x).hypot(c.1 - z) <= radius));
            }
            Some("fare") => self.fare = number(words.next())?.clamp(0.0, 80.0) as u32,
            Some("timetable") => {
                let first = time_of_day(words.next())?;
                let last = time_of_day(words.next())?;
                let every = (number(words.next())? as u32).max(1);
                self.timetable = Timetable { first, last, every };
            }
            Some("route") => self.route = points(words, 2)?,
            Some("stop") => {
                let position = (number(words.next())?, number(words.next())?);
                let heading = number(words.next())?;
                let name = words.collect::<Vec<_>>().join(" ");
                if name.is_empty() {
                    return Err("a stop needs a name".into());
                }
                self.stops.push(Stop {
                    name,
                    position,
                    heading,
                });
            }
            Some(other) => return Err(format!("unknown command {other}")),
        }
        Ok(())
    }

    /// What a vehicle can hit: building walls, trunks and lamp posts.
    pub fn obstacles(&self) -> Vec<Obstacle> {
        let posts = street::furniture(self).into_iter().map(|item| Obstacle {
            x: item.position.0,
            z: item.position.1,
            half: (0.15, 0.15),
            angle: 0.0,
        });
        self.buildings
            .iter()
            .flat_map(|b| {
                let next = b.corners.iter().cycle().skip(1);
                b.corners
                    .iter()
                    .zip(next)
                    .map(|(&a, &b)| Obstacle::wall(a, b))
            })
            .chain(posts)
            .collect()
    }

    /// Distance along the route to the point on it nearest `at`, and how far
    /// `at` is from the route. Only the part between `from - 40` and
    /// `from + 150` metres is searched, so a loop cannot make progress jump.
    pub fn progress(&self, at: Point, from: f64) -> (f64, f64) {
        let mut best = (from, f64::INFINITY);
        let mut start = 0.0;
        for pair in self.route.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dz) = (b.0 - a.0, b.1 - a.1);
            let length = dx.hypot(dz);
            if length > 0.0 && start + length >= from - 40.0 && start <= from + 150.0 {
                let t = ((at.0 - a.0) * dx + (at.1 - a.1) * dz) / (length * length);
                let t = t.clamp(0.0, 1.0);
                let distance = (at.0 - a.0 - dx * t).hypot(at.1 - a.1 - dz * t);
                if distance < best.1 {
                    best = (start + length * t, distance);
                }
            }
            start += length;
        }
        best
    }

    /// The point `distance` metres along the route.
    pub fn along(&self, distance: f64) -> Point {
        let mut left = distance.max(0.0);
        for pair in self.route.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            if left <= length && length > 0.0 {
                let t = left / length;
                return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            }
            left -= length;
        }
        self.route.last().copied().unwrap_or_default()
    }

    pub fn route_length(&self) -> f64 {
        self.route
            .windows(2)
            .map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1))
            .sum()
    }

    /// How far along the route each stop is.
    pub fn stop_distances(&self) -> Vec<f64> {
        let mut from = 0.0;
        self.stops
            .iter()
            .map(|stop| {
                // Stops are in order, so look onwards from the last one.
                let mut ahead = from;
                let mut best = (from, f64::INFINITY);
                while ahead <= self.route_length() {
                    let found = self.progress(stop.position, ahead);
                    if found.1 < best.1 && found.0 >= from {
                        best = found;
                    }
                    if best.1 < 1.0 {
                        break;
                    }
                    ahead += 100.0;
                }
                from = best.0;
                from
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: &str = "# test
building 10 0,0 10,0 10,10 0,10
building 10 50,50 60,50 60,60
route 0,-5 100,-5 100,100
stop 10 -5 1.57 First stop
stop 100 90 3.14 Last stop";

    #[test]
    fn reads_a_map_and_applies_edits() {
        let mut world = World::default();
        world.read(MAP).unwrap();
        assert_eq!(world.obstacles().len(), 7);
        assert_eq!(world.stops[1].name, "Last stop");
        world.read("clear 5 5 10").unwrap();
        assert_eq!(world.buildings.len(), 1);
        assert!(world.read("road nonsense").unwrap_err().contains("line 1"));
    }

    #[test]
    fn measures_along_the_route() {
        let mut world = World::default();
        world.read(MAP).unwrap();
        assert_eq!(world.route_length(), 205.0);
        assert_eq!(world.along(110.0), (100.0, 5.0));
        let distances = world.stop_distances();
        assert!((distances[0] - 10.0).abs() < 0.1 && (distances[1] - 195.0).abs() < 0.1);
    }
}
