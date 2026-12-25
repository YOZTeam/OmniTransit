//! Turns a map into scene meshes, grouped into square tiles so that only the
//! part around the camera is drawn.

use crate::scene::{Material, Mesh, Scene, Vertex};
use glam::{Mat4, Vec3};
use omnitransit_core::{
    position::WorldPosition,
    world::{AreaKind, Point, RoadKind, World},
};
use std::collections::BTreeMap;

/// Tile size in metres.
pub const TILE: f64 = 250.0;

/// A scene instance that belongs to one tile.
pub struct Tile {
    pub instance: usize,
    pub centre: Point,
    /// Part of the painted guide line.
    pub guide: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Paint {
    Park,
    Water,
    Pavement,
    Asphalt,
    Marking,
    Guide,
    Ballast,
    Rail,
    Wall(u8),
    Roof,
    Steel,
    Sign,
}

impl Paint {
    fn material(self) -> Material {
        let (rgb, roughness) = match self {
            Paint::Park => ([0.06, 0.16, 0.03], 1.0),
            Paint::Water => ([0.02, 0.10, 0.18], 0.15),
            Paint::Pavement => ([0.28, 0.24, 0.20], 0.9),
            Paint::Asphalt => ([0.035, 0.037, 0.04], 0.85),
            Paint::Marking => ([0.70, 0.70, 0.66], 0.6),
            Paint::Guide => ([0.01, 0.22, 0.75], 0.5),
            Paint::Ballast => ([0.10, 0.085, 0.07], 1.0),
            Paint::Rail => ([0.25, 0.23, 0.21], 0.3),
            // Whites, creams and the odd ochre of the town.
            Paint::Wall(0) => ([0.72, 0.68, 0.60], 0.85),
            Paint::Wall(1) => ([0.80, 0.79, 0.74], 0.85),
            Paint::Wall(2) => ([0.62, 0.46, 0.28], 0.85),
            Paint::Wall(_) => ([0.55, 0.34, 0.23], 0.85),
            Paint::Roof => ([0.30, 0.22, 0.18], 0.9),
            Paint::Steel => ([0.12, 0.13, 0.14], 0.4),
            Paint::Sign => ([0.85, 0.16, 0.02], 0.5),
        };
        Material::plain(rgb, roughness)
    }
}

type Key = (i32, i32, Paint);

/// Collects triangles per tile and paint, relative to the tile's centre.
#[derive(Default)]
struct Builder(BTreeMap<Key, (Vec<Vertex>, Vec<u32>)>);

fn tile_of(p: Point) -> (i32, i32) {
    ((p.0 / TILE).floor() as i32, (p.1 / TILE).floor() as i32)
}

fn centre_of(tile: (i32, i32)) -> Point {
    (
        (f64::from(tile.0) + 0.5) * TILE,
        (f64::from(tile.1) + 0.5) * TILE,
    )
}

type Corner = (Point, f64);

impl Builder {
    /// A flat convex polygon facing `normal`. The whole polygon goes to the
    /// tile holding its first corner.
    fn face(&mut self, paint: Paint, corners: &[Corner], normal: Vec3) {
        let tile = tile_of(corners[0].0);
        let origin = centre_of(tile);
        let (vertices, indices) = self.0.entry((tile.0, tile.1, paint)).or_default();
        let base = vertices.len() as u32;
        let local: Vec<Vec3> = corners
            .iter()
            .map(|&((x, z), y)| Vec3::new((x - origin.0) as f32, y as f32, (z - origin.1) as f32))
            .collect();
        // The shader expects the front face to be counter-clockwise.
        let flip = (local[1] - local[0]).cross(local[2] - local[0]).dot(normal) < 0.0;
        vertices.extend(local.iter().map(|p| Vertex {
            position: p.to_array(),
            normal: normal.to_array(),
            uv: [0.0; 2],
        }));
        for i in 1..corners.len() as u32 - 1 {
            let (a, b) = if flip { (i + 1, i) } else { (i, i + 1) };
            indices.extend([base, base + a, base + b]);
        }
    }

    fn flat(&mut self, paint: Paint, corners: &[Point], y: f64) {
        let corners: Vec<Corner> = corners.iter().map(|&p| (p, y)).collect();
        self.face(paint, &corners, Vec3::Y);
    }

    /// A strip of the given width along a line, with round joints.
    fn ribbon(&mut self, paint: Paint, points: &[Point], width: f64, y: f64) {
        let half = width / 2.0;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            if length == 0.0 {
                continue;
            }
            let side = (-(b.1 - a.1) / length * half, (b.0 - a.0) / length * half);
            // Long stretches are cut up so that each part is in the right tile.
            let parts = (length / 50.0).ceil() as usize;
            let at = |i: usize| {
                let t = i as f64 / parts as f64;
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            };
            for i in 0..parts {
                let (p, q) = (at(i), at(i + 1));
                self.flat(
                    paint,
                    &[
                        (p.0 + side.0, p.1 + side.1),
                        (q.0 + side.0, q.1 + side.1),
                        (q.0 - side.0, q.1 - side.1),
                        (p.0 - side.0, p.1 - side.1),
                    ],
                    y,
                );
            }
        }
        if width > 1.0 {
            for &p in points {
                let circle: Vec<Point> = (0..10)
                    .map(|i| {
                        let (s, c) = (f64::from(i) * std::f64::consts::TAU / 10.0).sin_cos();
                        (p.0 + c * half, p.1 + s * half)
                    })
                    .collect();
                // A hair lower than the strips, so the two never flicker.
                self.flat(paint, &circle, y - 0.002);
            }
        }
    }

    /// An upright block with the given footprint.
    fn prism(&mut self, wall: Paint, roof: Paint, corners: &[Point], bottom: f64, top: f64) {
        let turn = area(corners).signum();
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let normal = Vec3::new((b.1 - a.1) as f32, 0.0, -(b.0 - a.0) as f32) * turn as f32;
            self.face(
                wall,
                &[(a, bottom), (b, bottom), (b, top), (a, top)],
                normal.normalize_or_zero(),
            );
        }
        for triangle in triangulate(corners) {
            self.flat(roof, &triangle, top);
        }
    }
}

/// Twice the signed area of a polygon.
fn area(corners: &[Point]) -> f64 {
    corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum()
}

/// Cuts a simple polygon into triangles by clipping ears.
fn triangulate(corners: &[Point]) -> Vec<[Point; 3]> {
    let turn = area(corners).signum();
    let cross = |a: Point, b: Point, c: Point| {
        ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)) * turn
    };
    let mut left = corners.to_vec();
    let mut triangles = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let (a, b, c) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            cross(a, b, c) > 0.0
                && !left.iter().any(|&p| {
                    p != a
                        && p != b
                        && p != c
                        && cross(a, b, p) >= 0.0
                        && cross(b, c, p) >= 0.0
                        && cross(c, a, p) >= 0.0
                })
        });
        // A broken outline has no ear: keep what has been cut so far.
        let Some(i) = ear else { return triangles };
        triangles.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    triangles.push([left[0], left[1], left[2]]);
    triangles
}

fn rectangle(centre: Point, forward: Point, length: f64, width: f64) -> [Point; 4] {
    let (f, r) = (forward, (-forward.1, forward.0));
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(i, j)| {
        (
            centre.0 + f.0 * i * length / 2.0 + r.0 * j * width / 2.0,
            centre.1 + f.1 * i * length / 2.0 + r.1 * j * width / 2.0,
        )
    })
}

/// Adds the map to the scene and returns what was added.
pub fn build(world: &World, scene: &mut Scene) -> Vec<Tile> {
    let mut builder = Builder::default();
    for (kind, corners) in &world.areas {
        let paint = match kind {
            AreaKind::Park => Paint::Park,
            AreaKind::Water => Paint::Water,
        };
        for triangle in triangulate(corners) {
            builder.flat(paint, &triangle, 0.01);
        }
    }
    for road in &world.roads {
        if road.kind == RoadKind::Foot {
            builder.ribbon(Paint::Pavement, &road.points, road.width, 0.02);
            continue;
        }
        if road.kind != RoadKind::Service {
            builder.ribbon(Paint::Pavement, &road.points, road.width + 3.0, 0.02);
        }
        let y = match road.kind {
            RoadKind::Major => 0.06,
            RoadKind::Minor => 0.05,
            _ => 0.04,
        };
        builder.ribbon(Paint::Asphalt, &road.points, road.width, y);
        if road.kind == RoadKind::Major && !road.oneway {
            for pair in road.points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let length = (b.0 - a.0).hypot(b.1 - a.1);
                let mut s = 1.0;
                while s + 3.0 < length {
                    let at = |d: f64| {
                        (
                            a.0 + (b.0 - a.0) * d / length,
                            a.1 + (b.1 - a.1) * d / length,
                        )
                    };
                    builder.ribbon(Paint::Marking, &[at(s), at(s + 3.0)], 0.15, 0.08);
                    s += 9.0;
                }
            }
        }
    }
    for rail in &world.rails {
        builder.ribbon(Paint::Ballast, rail, 3.0, 0.03);
        for side in [-0.72, 0.72] {
            for pair in rail.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let length = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
                let offset = (-(b.1 - a.1) / length * side, (b.0 - a.0) / length * side);
                let line = [a, b].map(|p| (p.0 + offset.0, p.1 + offset.1));
                builder.ribbon(Paint::Rail, &line, 0.1, 0.16);
            }
        }
    }
    for (index, building) in world.buildings.iter().enumerate() {
        let wall = Paint::Wall((index * 7 % 11 % 4) as u8);
        builder.prism(wall, Paint::Roof, &building.corners, 0.0, building.height);
    }
    for stop in &world.stops {
        let (sin, cos) = stop.heading.sin_cos();
        let (forward, right) = ((sin, -cos), (cos, sin));
        let out = |side: f64, along: f64| {
            (
                stop.position.0 + right.0 * side + forward.0 * along,
                stop.position.1 + right.1 * side + forward.1 * along,
            )
        };
        let block = |b: &mut Builder, paint, side, along, size: (f64, f64), y: (f64, f64)| {
            let corners = rectangle(out(side, along), forward, size.0, size.1);
            b.prism(paint, paint, &corners, y.0, y.1);
        };
        // A shelter on the pavement, a flag on a pole and a box on the road.
        for along in [-5.5, -2.5] {
            block(
                &mut builder,
                Paint::Steel,
                6.4,
                along,
                (0.12, 0.12),
                (0.0, 2.5),
            );
        }
        block(
            &mut builder,
            Paint::Steel,
            5.9,
            -4.0,
            (3.6, 1.6),
            (2.5, 2.62),
        );
        block(&mut builder, Paint::Steel, 4.6, 1.0, (0.1, 0.1), (0.0, 2.6));
        block(&mut builder, Paint::Sign, 4.6, 1.0, (0.08, 0.7), (2.6, 3.2));
        for side in [-1.5, 1.5] {
            let line = [out(side, -13.0), out(side, 1.0)];
            builder.ribbon(Paint::Marking, &line, 0.15, 0.085);
        }
    }
    builder.ribbon(Paint::Guide, &world.route, 0.35, 0.09);

    let mut materials = BTreeMap::new();
    let mut tiles = Vec::new();
    for ((x, z, paint), (vertices, indices)) in builder.0 {
        let material = *materials
            .entry(paint)
            .or_insert_with(|| scene.add_material(paint.material()));
        let mesh = scene.add_mesh(Mesh {
            vertices,
            indices,
            material,
        });
        let centre = centre_of((x, z));
        tiles.push(Tile {
            instance: scene.instances.len(),
            centre,
            guide: paint == Paint::Guide,
        });
        scene.place(
            mesh,
            WorldPosition::new(centre.0, 0.0, centre.1),
            Mat4::IDENTITY,
        );
    }

    // The ground under everything.
    let [west, north, east, south] = world.bounds;
    let centre = ((west + east) / 2.0, (north + south) / 2.0);
    let ground = scene.add_material(Material::plain([0.24, 0.19, 0.11], 1.0));
    let mesh = scene.add_mesh(crate::test_scene::cube(ground));
    let size = Vec3::new(
        (east - west) as f32 + 1000.0,
        1.0,
        (south - north) as f32 + 1000.0,
    );
    scene.place(
        mesh,
        WorldPosition::new(centre.0, -0.51, centre.1),
        Mat4::from_scale(size),
    );
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangulates_a_concave_outline() {
        let l = [
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 1.0),
            (1.0, 1.0),
            (1.0, 4.0),
            (0.0, 4.0),
        ];
        let sum: f64 = triangulate(&l).iter().map(|t| area(t).abs() / 2.0).sum();
        assert_eq!(sum, 7.0);
    }
}
