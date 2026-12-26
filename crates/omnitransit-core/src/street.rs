//! Where the trees, palms and street lamps of a map stand. They are placed
//! from the roads, the same way every time, and the bus collides with them.

use crate::world::{AreaKind, Point, RoadKind, World};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Palm,
    Tree,
    Lamp,
}

#[derive(Debug, Clone, Copy)]
pub struct Item {
    pub kind: Kind,
    pub position: Point,
    /// Unit vector from the item towards its road.
    pub toward: Point,
    /// Height relative to the usual one.
    pub size: f64,
}

/// Distance from the edge of the road to the trunk or pole.
const SETBACK: f64 = 1.1;
/// Nothing is placed this close to a stop.
const STOP_CLEARANCE: f64 = 18.0;
/// Street corners stay open so that long vehicles can turn.
const CORNER_CLEARANCE: f64 = 11.0;
const CELL: f64 = 30.0;

/// Indices of things by the grid cells they reach into.
#[derive(Default)]
struct Grid(HashMap<(i32, i32), Vec<usize>>);

fn cell(p: Point) -> (i32, i32) {
    ((p.0 / CELL).floor() as i32, (p.1 / CELL).floor() as i32)
}

impl Grid {
    fn insert(&mut self, index: usize, points: &[Point], margin: f64) {
        let mut min = (f64::MAX, f64::MAX);
        let mut max = (f64::MIN, f64::MIN);
        for p in points {
            min = (min.0.min(p.0), min.1.min(p.1));
            max = (max.0.max(p.0), max.1.max(p.1));
        }
        let (a, b) = (
            cell((min.0 - margin, min.1 - margin)),
            cell((max.0 + margin, max.1 + margin)),
        );
        for x in a.0..=b.0 {
            for z in a.1..=b.1 {
                self.0.entry((x, z)).or_default().push(index);
            }
        }
    }

    fn near(&self, p: Point) -> &[usize] {
        self.0.get(&cell(p)).map_or(&[], Vec::as_slice)
    }
}

fn distance_to_segment(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dz * dz;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / length).clamp(0.0, 1.0)
    };
    (p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dz * t)
}

fn edges(corners: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    corners
        .iter()
        .copied()
        .zip(corners.iter().copied().cycle().skip(1))
}

fn inside(p: Point, corners: &[Point]) -> bool {
    edges(corners)
        .filter(|(a, b)| {
            (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0)
        })
        .count()
        % 2
        == 1
}

/// A number in `0..1` that depends only on the place and `salt`.
fn chance(p: Point, salt: u64) -> f64 {
    let mut h = (p.0 * 10.0).round() as i64 as u64;
    h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((p.1 * 10.0).round() as i64 as u64);
    h = (h ^ salt).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 31;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    ((h >> 40) as f64) / f64::from(1u32 << 24)
}

struct Ground<'a> {
    world: &'a World,
    /// Road and rail pieces with the half width they keep clear.
    ways: Vec<(Point, Point, f64)>,
    way_grid: Grid,
    building_grid: Grid,
    /// Points where two or more roads meet.
    junctions: Vec<Point>,
    junction_grid: Grid,
    items: Vec<Item>,
    item_grid: Grid,
}

impl Ground<'_> {
    fn free(&self, p: Point, reach: f64) -> bool {
        let on_way = self.way_grid.near(p).iter().any(|&i| {
            let (a, b, half) = self.ways[i];
            distance_to_segment(p, a, b) < half
        });
        let on_building = self.building_grid.near(p).iter().any(|&i| {
            let corners = &self.world.buildings[i].corners;
            inside(p, corners) || edges(corners).any(|(a, b)| distance_to_segment(p, a, b) < reach)
        });
        let crowded = self.item_grid.near(p).iter().any(|&i| {
            let other = self.items[i].position;
            (other.0 - p.0).hypot(other.1 - p.1) < 4.0
        });
        let at_stop = self
            .world
            .stops
            .iter()
            .any(|s| (s.position.0 - p.0).hypot(s.position.1 - p.1) < STOP_CLEARANCE);
        let in_water = self
            .world
            .areas
            .iter()
            .any(|(kind, corners)| *kind == AreaKind::Water && inside(p, corners));
        let at_corner = self.junction_grid.near(p).iter().any(|&i| {
            let j = self.junctions[i];
            (j.0 - p.0).hypot(j.1 - p.1) < CORNER_CLEARANCE
        });
        !(on_way || on_building || crowded || at_stop || at_corner || in_water)
    }

    /// Places `kind` every `spacing` metres along the line.
    /// `side` picks the pavement for each place, or none.
    fn line(
        &mut self,
        points: &[Point],
        width: f64,
        kind: Kind,
        (start, spacing): (f64, f64),
        side: impl Fn(usize, Point) -> &'static [f64],
    ) {
        let reach = match kind {
            Kind::Palm => 2.0,
            Kind::Tree => 2.2,
            Kind::Lamp => 0.6,
        };
        let (mut next, mut walked, mut count) = (start, 0.0, 0);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            while next < walked + length {
                let t = (next - walked) / length;
                let centre = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                let right = (-(b.1 - a.1) / length, (b.0 - a.0) / length);
                for &s in side(count, centre) {
                    let out = width / 2.0 + SETBACK;
                    let p = (centre.0 + right.0 * s * out, centre.1 + right.1 * s * out);
                    if self.free(p, reach) {
                        self.item_grid.insert(self.items.len(), &[p], 4.0);
                        self.items.push(Item {
                            kind,
                            position: p,
                            toward: (-right.0 * s, -right.1 * s),
                            size: 0.8 + 0.4 * chance(p, 7),
                        });
                    }
                }
                next += spacing;
                count += 1;
            }
            walked += length;
        }
    }
}

/// Everything that stands along the streets of `world`.
pub fn furniture(world: &World) -> Vec<Item> {
    let mut ground = Ground {
        world,
        ways: Vec::new(),
        way_grid: Grid::default(),
        building_grid: Grid::default(),
        junctions: Vec::new(),
        junction_grid: Grid::default(),
        items: Vec::new(),
        item_grid: Grid::default(),
    };
    let roads = world.roads.iter().map(|r| (&r.points, r.width / 2.0 + 0.6));
    let rails = world.rails.iter().map(|r| (r, 2.5));
    for (points, half) in roads.chain(rails) {
        for pair in points.windows(2) {
            ground
                .way_grid
                .insert(ground.ways.len(), pair, half.max(1.0));
            ground.ways.push((pair[0], pair[1], half));
        }
    }
    for (index, building) in world.buildings.iter().enumerate() {
        ground.building_grid.insert(index, &building.corners, 3.0);
    }
    let mut uses: HashMap<(i64, i64), u32> = HashMap::new();
    for road in &world.roads {
        for (i, p) in road.points.iter().enumerate() {
            // A point in the middle of a road already counts as two ends.
            let ends = if i == 0 || i == road.points.len() - 1 {
                1
            } else {
                2
            };
            let key = ((p.0 * 10.0).round() as i64, (p.1 * 10.0).round() as i64);
            *uses.entry(key).or_default() += ends;
        }
    }
    for road in &world.roads {
        for &p in &road.points {
            let key = ((p.0 * 10.0).round() as i64, (p.1 * 10.0).round() as i64);
            if uses.remove(&key).is_some_and(|n| n >= 3) {
                ground
                    .junction_grid
                    .insert(ground.junctions.len(), &[p], CORNER_CLEARANCE);
                ground.junctions.push(p);
            }
        }
    }
    // Lamps first, so that trees make room for them.
    let streets = || {
        world
            .roads
            .iter()
            .filter(|r| matches!(r.kind, RoadKind::Major | RoadKind::Minor))
    };
    for road in streets() {
        ground.line(&road.points, road.width, Kind::Lamp, (8.0, 32.0), |i, _| {
            if i % 2 == 0 { &[1.0] } else { &[-1.0] }
        });
    }
    for road in streets() {
        if road.kind == RoadKind::Major {
            ground.line(
                &road.points,
                road.width,
                Kind::Palm,
                (16.0, 16.0),
                |_, _| &[-1.0, 1.0],
            );
        } else {
            ground.line(
                &road.points,
                road.width,
                Kind::Tree,
                (12.0, 14.0),
                |_, p| match chance(p, 3) {
                    c if c < 0.25 => &[-1.0],
                    c if c < 0.5 => &[1.0],
                    _ => &[],
                },
            );
        }
    }
    ground.items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stands_beside_the_road_and_away_from_stops() {
        let mut world = World::default();
        world
            .read("bounds -100 -100 300 100\nroad major 8 0 0,0 200,0\nstop 100 3 90 Here\n")
            .expect("map reads");
        let items = furniture(&world);
        assert!(items.iter().any(|i| i.kind == Kind::Palm));
        assert!(items.iter().any(|i| i.kind == Kind::Lamp));
        for item in &items {
            assert!(item.position.1.abs() > 4.5);
            assert!((item.position.0 - 100.0).hypot(item.position.1 - 3.0) >= STOP_CLEARANCE);
        }
    }
}
