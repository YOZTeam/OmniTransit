//! Turns a map into scene meshes, grouped into square tiles so that only the
//! part around the camera is drawn.

use crate::scene::{Material, Mesh, Scene, Texture, Vertex};
use crate::textures;
use glam::{Mat4, Vec2, Vec3};
use omnitransit_core::{
    position::WorldPosition,
    street,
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
    Ground,
    Park,
    Water,
    Pavement,
    Kerb,
    Asphalt,
    Marking,
    Guide,
    Ballast,
    Rail,
    /// Wall colour without openings.
    Wall(u8),
    /// Wall colour and window style.
    Upper(u8, u8),
    /// Wall colour and shop or door style.
    Lower(u8, u8),
    Roof,
    Steel,
    Sign,
    Trunk,
    Leaves(u8),
    Lamp,
}

/// A colour texture, its average brightness and its surface map.
#[derive(Clone, Copy)]
struct Look {
    colour: usize,
    mean: f32,
    surface: usize,
}

/// The textures of the town.
struct Art {
    asphalt: Look,
    paving: Look,
    ground: Look,
    leaves: Look,
    roof: Look,
    plaster: Look,
    upper: [Look; 2],
    lower: [Look; 2],
}

impl Art {
    fn new(scene: &mut Scene) -> Self {
        let mut add = |colour: Texture, surface: Texture| {
            // The walls are painted light so that the wall colour shows as it is.
            let mean = textures::mean(&colour);
            let first = scene.textures.len();
            scene.textures.push(colour);
            scene.textures.push(surface);
            Look {
                colour: first,
                mean,
                surface: first + 1,
            }
        };
        Self {
            asphalt: add(textures::asphalt(), textures::asphalt_surface()),
            paving: add(textures::paving(), textures::paving_surface()),
            ground: add(textures::ground(), textures::ground_surface()),
            leaves: add(textures::leaves(), textures::leaves_surface()),
            roof: add(textures::roof(), textures::roof_surface()),
            plaster: add(textures::plaster(), textures::plaster_surface()),
            upper: [0, 1].map(|i| add(textures::upper_floor(i), textures::upper_floor_surface(i))),
            lower: [0, 1]
                .map(|i| add(textures::ground_floor(i), textures::ground_floor_surface(i))),
        }
    }
}

/// Whites, creams and the odd ochre of the town.
fn wall_colour(index: u8) -> [f32; 3] {
    match index {
        0 => [0.72, 0.68, 0.60],
        1 => [0.80, 0.79, 0.74],
        2 => [0.66, 0.48, 0.28],
        _ => [0.60, 0.36, 0.24],
    }
}

impl Paint {
    /// Metres covered by one repeat of the texture, for flat surfaces.
    fn tile_size(self) -> f64 {
        match self {
            Paint::Asphalt => 4.0,
            Paint::Pavement | Paint::Kerb => 1.6,
            Paint::Ground | Paint::Park => 16.0,
            Paint::Leaves(_) => 1.5,
            _ => 4.0,
        }
    }

    fn material(self, art: &Art) -> Material {
        let (rgb, roughness, texture) = match self {
            Paint::Ground => ([0.24, 0.19, 0.11], 1.0, Some(art.ground)),
            Paint::Park => ([0.07, 0.17, 0.03], 1.0, Some(art.ground)),
            Paint::Water => ([0.02, 0.10, 0.18], 0.15, None),
            Paint::Pavement => ([0.30, 0.24, 0.19], 0.9, Some(art.paving)),
            Paint::Kerb => ([0.50, 0.49, 0.45], 0.8, Some(art.paving)),
            Paint::Asphalt => ([0.065, 0.066, 0.070], 0.8, Some(art.asphalt)),
            Paint::Marking => ([0.70, 0.70, 0.66], 0.6, None),
            Paint::Guide => ([0.01, 0.22, 0.75], 0.5, None),
            Paint::Ballast => ([0.10, 0.085, 0.07], 1.0, Some(art.asphalt)),
            Paint::Rail => ([0.25, 0.23, 0.21], 0.3, None),
            Paint::Wall(c) => (wall_colour(c), 0.85, Some(art.plaster)),
            // Not divided by the mean: the dark windows must stay dark.
            Paint::Upper(c, style) => (
                wall_colour(c),
                0.85,
                Some(Look {
                    mean: 0.82,
                    ..art.upper[usize::from(style)]
                }),
            ),
            Paint::Lower(c, style) => (
                wall_colour(c),
                0.85,
                Some(Look {
                    mean: 0.82,
                    ..art.lower[usize::from(style)]
                }),
            ),
            Paint::Roof => ([0.34, 0.24, 0.19], 0.9, Some(art.roof)),
            Paint::Steel => ([0.12, 0.13, 0.14], 0.4, None),
            Paint::Sign => ([0.85, 0.16, 0.02], 0.5, None),
            Paint::Trunk => ([0.11, 0.075, 0.045], 1.0, Some(art.asphalt)),
            Paint::Leaves(0) => ([0.045, 0.13, 0.028], 0.9, Some(art.leaves)),
            Paint::Leaves(_) => ([0.085, 0.17, 0.030], 0.9, Some(art.leaves)),
            Paint::Lamp => ([0.80, 0.78, 0.66], 0.3, None),
        };
        let mean = texture.map_or(1.0, |look| look.mean);
        Material {
            texture: texture.map(|look| look.colour),
            surface: texture.map(|look| look.surface),
            gloss_mask: matches!(self, Paint::Upper(..) | Paint::Lower(..)),
            night_light: matches!(self, Paint::Lamp),
            ..Material::plain(rgb.map(|c| c / mean), roughness)
        }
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
    /// A triangle fan with a normal and texture place for each corner. The
    /// whole of it goes to the tile holding its first corner.
    fn polygon(&mut self, paint: Paint, corners: &[Corner], normals: &[Vec3], uvs: &[Vec2]) {
        let tile = tile_of(corners[0].0);
        let origin = centre_of(tile);
        let (vertices, indices) = self.0.entry((tile.0, tile.1, paint)).or_default();
        let base = vertices.len() as u32;
        let local: Vec<Vec3> = corners
            .iter()
            .map(|&((x, z), y)| Vec3::new((x - origin.0) as f32, y as f32, (z - origin.1) as f32))
            .collect();
        // The shader expects the front face to be counter-clockwise.
        let flip = (local[1] - local[0])
            .cross(local[2] - local[0])
            .dot(normals[0])
            < 0.0;
        vertices.extend((0..local.len()).map(|i| Vertex {
            position: local[i].to_array(),
            normal: normals[i].to_array(),
            uv: uvs[i].to_array(),
        }));
        for i in 1..corners.len() as u32 - 1 {
            let (a, b) = if flip { (i + 1, i) } else { (i, i + 1) };
            indices.extend([base, base + a, base + b]);
        }
    }

    /// A flat convex polygon facing `normal`, textured by its place in the
    /// world.
    fn face(&mut self, paint: Paint, corners: &[Corner], normal: Vec3) {
        let size = paint.tile_size();
        let uvs: Vec<Vec2> = corners
            .iter()
            .map(|&((x, z), y)| {
                if normal.y.abs() > 0.5 {
                    Vec2::new((x / size) as f32, (z / size) as f32)
                } else {
                    let along = if normal.x.abs() > normal.z.abs() {
                        z
                    } else {
                        x
                    };
                    Vec2::new((along / size) as f32, (-y / size) as f32)
                }
            })
            .collect();
        self.polygon(paint, corners, &vec![normal; corners.len()], &uvs);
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

    /// The walls and roof of a building: shops and doors below, windows above.
    fn house(&mut self, colour: u8, seed: usize, corners: &[Point], height: f64) {
        const LOWER: f64 = 3.2;
        let turn = area(corners).signum();
        let floors = ((height - LOWER) / 3.0).round().max(0.0);
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let normal = Vec3::new((b.1 - a.1) as f32, 0.0, -(b.0 - a.0) as f32) * turn as f32;
            let normal = normal.normalize_or_zero();
            let length = (b.0 - a.0).hypot(b.1 - a.1);
            let mut wall = |paint, bottom: f64, top: f64, u: f64, v: f64| {
                let uvs = [(0.0, v), (u, v), (u, 0.0), (0.0, 0.0)]
                    .map(|(u, v)| Vec2::new(u as f32, v as f32));
                let corners = [(a, bottom), (b, bottom), (b, top), (a, top)];
                self.polygon(paint, &corners, &[normal; 4], &uvs);
            };
            // Too narrow or too low for an opening.
            let bays = (length / 3.2).round();
            if bays < 1.0 || height < 2.8 {
                wall(Paint::Wall(colour), 0.0, height, length / 3.0, height / 3.0);
                continue;
            }
            let pick = seed + i;
            let low = height.min(LOWER);
            wall(
                Paint::Lower(colour, u8::from(!pick.is_multiple_of(3))),
                0.0,
                low,
                bays,
                1.0,
            );
            if floors >= 1.0 {
                let style = u8::from(pick % 5 > 2);
                wall(Paint::Upper(colour, style), low, height, bays, floors);
            } else if height > low {
                wall(Paint::Wall(colour), low, height, length / 3.0, 0.3);
            }
        }
        for triangle in triangulate(corners) {
            self.flat(Paint::Roof, &triangle, height);
        }
    }

    /// A rough ball of leaves.
    fn canopy(&mut self, paint: Paint, centre: Point, y: f64, size: (f64, f64)) {
        const T: f64 = 1.618;
        const POINTS: [[f64; 3]; 12] = [
            [-1.0, T, 0.0],
            [1.0, T, 0.0],
            [-1.0, -T, 0.0],
            [1.0, -T, 0.0],
            [0.0, -1.0, T],
            [0.0, 1.0, T],
            [0.0, -1.0, -T],
            [0.0, 1.0, -T],
            [T, 0.0, -1.0],
            [T, 0.0, 1.0],
            [-T, 0.0, -1.0],
            [-T, 0.0, 1.0],
        ];
        #[rustfmt::skip]
        const FACES: [[usize; 3]; 20] = [
            [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
            [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
            [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
            [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
        ];
        let length = (1.0 + T * T).sqrt();
        for face in FACES {
            let mut corners = [(centre, y); 3];
            let mut normals = [Vec3::Y; 3];
            let mut uvs = [Vec2::ZERO; 3];
            for (n, &i) in face.iter().enumerate() {
                let [x, up, z] = POINTS[i].map(|c| c / length);
                // Uneven, but the same for every face that shares the corner.
                let bulge = 0.8 + 0.4 * ((i * 7 + centre.0.abs() as usize) % 5) as f64 / 4.0;
                let p = (centre.0 + x * size.0 * bulge, centre.1 + z * size.0 * bulge);
                corners[n] = (p, y + up * size.1 * bulge);
                normals[n] = Vec3::new(x as f32, up as f32, z as f32);
                uvs[n] = Vec2::new(
                    ((p.0 + p.1 * 0.3) / 1.5) as f32,
                    ((corners[n].1 + p.1) / 1.5) as f32,
                );
            }
            // `polygon` takes its winding from the first normal.
            let flat = (normals[0] + normals[1] + normals[2]) / 3.0;
            let first = normals[0];
            normals[0] = (first + flat).normalize_or_zero();
            self.polygon(paint, &corners, &normals, &uvs);
        }
    }

    /// A trunk that narrows upwards.
    fn trunk(&mut self, centre: Point, height: f64, bottom: f64, top: f64) {
        const SIDES: usize = 6;
        let at = |i: usize, radius: f64| {
            let (s, c) = (i as f64 * std::f64::consts::TAU / SIDES as f64).sin_cos();
            (
                (centre.0 + c * radius, centre.1 + s * radius),
                Vec3::new(c as f32, 0.0, s as f32),
            )
        };
        for i in 0..SIDES {
            let (a, b) = (at(i, bottom), at(i + 1, bottom));
            let (c, d) = (at(i + 1, top), at(i, top));
            let corners = [(a.0, 0.0), (b.0, 0.0), (c.0, height), (d.0, height)];
            let uvs = [
                (0.0, 0.0),
                (0.3, 0.0),
                (0.3, -height / 2.0),
                (0.0, -height / 2.0),
            ]
            .map(|(u, v)| Vec2::new(u as f32, v as f32));
            self.polygon(Paint::Trunk, &corners, &[a.1, b.1, c.1, d.1], &uvs);
        }
    }

    fn palm(&mut self, centre: Point, size: f64) {
        let height = 6.0 * size;
        self.trunk(centre, height, 0.22, 0.14);
        let turn = (centre.0 + centre.1).rem_euclid(1.0);
        for i in 0..9 {
            let angle = (f64::from(i) / 9.0 + turn) * std::f64::consts::TAU;
            let (s, c) = angle.sin_cos();
            let droop = if i % 2 == 0 { 1.0 } else { 0.5 };
            // Two pieces, rising from the crown and then hanging.
            let spine = [
                (0.0, height, 0.05),
                (1.3 * size, height + 0.55 * size, 0.42),
                (2.7 * size, height - droop * size, 0.03),
            ];
            for pair in spine.windows(2) {
                let point = |(out, y, half): (f64, f64, f64), side: f64| {
                    (
                        (
                            centre.0 + c * out - s * half * side,
                            centre.1 + s * out + c * half * side,
                        ),
                        y,
                    )
                };
                let corners = [
                    point(pair[0], -1.0),
                    point(pair[1], -1.0),
                    point(pair[1], 1.0),
                    point(pair[0], 1.0),
                ];
                self.face(Paint::Leaves(1), &corners, Vec3::Y);
            }
        }
        self.canopy(Paint::Trunk, centre, height, (0.3, 0.35));
    }

    fn tree(&mut self, centre: Point, size: f64) {
        self.trunk(centre, 2.6 * size, 0.18, 0.12);
        let green = Paint::Leaves(u8::from((centre.0.abs() as usize).is_multiple_of(3)));
        self.canopy(green, centre, 3.6 * size, (1.6 * size, 1.4 * size));
    }

    fn lamp(&mut self, foot: Point, toward: Point) {
        let pole = rectangle(foot, toward, 0.16, 0.16);
        self.prism(Paint::Steel, Paint::Steel, &pole, 0.0, 6.5);
        let at = |d: f64| (foot.0 + toward.0 * d, foot.1 + toward.1 * d);
        let arm = rectangle(at(0.7), toward, 1.4, 0.09);
        self.prism(Paint::Steel, Paint::Steel, &arm, 6.4, 6.5);
        let head = rectangle(at(1.55), toward, 0.6, 0.28);
        self.prism(Paint::Steel, Paint::Steel, &head, 6.38, 6.55);
        let glass = rectangle(at(1.55), toward, 0.45, 0.18);
        self.prism(Paint::Lamp, Paint::Lamp, &glass, 6.33, 6.38);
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
    let art = Art::new(scene);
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
        if road.kind != RoadKind::Service {
            builder.ribbon(Paint::Kerb, &road.points, road.width + 0.4, 0.03);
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
        let colour = (index * 7 % 11 % 4) as u8;
        builder.house(colour, index, &building.corners, building.height);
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
    for item in street::furniture(world) {
        match item.kind {
            street::Kind::Palm => builder.palm(item.position, item.size),
            street::Kind::Tree => builder.tree(item.position, item.size),
            street::Kind::Lamp => builder.lamp(item.position, item.toward),
        }
    }

    let mut materials = BTreeMap::new();
    let mut tiles = Vec::new();
    for ((x, z, paint), (vertices, indices)) in builder.0 {
        let material = *materials
            .entry(paint)
            .or_insert_with(|| scene.add_material(paint.material(&art)));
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
    let ground = scene.add_material(Paint::Ground.material(&art));
    // One big sheet, its texture placed by its size.
    let half = (
        ((east - west) / 2.0 + 500.0) as f32,
        ((south - north) / 2.0 + 500.0) as f32,
    );
    let repeat = Paint::Ground.tile_size() as f32;
    let vertices = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)]
        .map(|(x, z)| Vertex {
            position: [x * half.0, 0.0, z * half.1],
            normal: [0.0, 1.0, 0.0],
            uv: [x * half.0 / repeat, z * half.1 / repeat],
        })
        .to_vec();
    let mesh = scene.add_mesh(Mesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        material: ground,
    });
    scene.place(
        mesh,
        WorldPosition::new(centre.0, -0.02, centre.1),
        Mat4::IDENTITY,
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
