//! The M2 test track: a loop road, a slalom, a bus bay and some walls.

use crate::scene::{Material, Mesh, Scene, Vertex};
use glam::{Mat4, Quat, Vec3};
use omnitransit_core::{position::WorldPosition, vehicle::Obstacle};

/// A unit cube centred on the origin.
pub fn cube(material: usize) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for normal in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let u = if normal.y.abs() > 0.5 {
            Vec3::X
        } else {
            Vec3::Y.cross(normal)
        };
        let v = normal.cross(u);
        let base = vertices.len() as u32;
        for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            vertices.push(Vertex {
                position: ((normal + u * a + v * b) * 0.5).to_array(),
                normal: normal.to_array(),
                uv: [a * 0.5 + 0.5, b * 0.5 + 0.5],
            });
        }
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    Mesh {
        vertices,
        indices,
        material,
    }
}

fn block(scene: &mut Scene, rgb: [f32; 3], roughness: f32) -> usize {
    let material = scene.add_material(Material::plain(rgb, roughness));
    scene.add_mesh(cube(material))
}

/// Places a box, turned `yaw` radians clockwise from north.
fn place(scene: &mut Scene, mesh: usize, centre: [f64; 3], size: [f32; 3], yaw: f64) {
    let local = Mat4::from_rotation_translation(Quat::from_rotation_y(-yaw as f32), Vec3::ZERO)
        * Mat4::from_scale(Vec3::from(size));
    let position = WorldPosition::new(centre[0], centre[1], centre[2]);
    scene.place(mesh, position, local);
}

/// Radius of the two bends of the loop, in metres.
const BEND: f64 = 30.0;
/// Half length of the two straights.
const STRAIGHT: f64 = 60.0;

/// The track and the obstacles the bus can hit. The loop's east straight is at
/// x = 0, so a bus at the origin heading north is in the right place.
pub fn track() -> (Scene, Vec<Obstacle>) {
    let mut scene = Scene::default();
    let mut obstacles = Vec::new();
    let ground = block(&mut scene, [0.19, 0.22, 0.11], 1.0);
    let asphalt = block(&mut scene, [0.035, 0.037, 0.04], 0.85);
    let paint = block(&mut scene, [0.75, 0.75, 0.72], 0.6);
    let yellow = block(&mut scene, [0.80, 0.55, 0.03], 0.6);
    let cone = block(&mut scene, [0.85, 0.16, 0.02], 0.7);
    let wall = block(&mut scene, [0.45, 0.42, 0.36], 0.9);
    let ochre = block(&mut scene, [0.55, 0.30, 0.16], 0.85);
    let white = block(&mut scene, [0.72, 0.68, 0.60], 0.85);

    place(
        &mut scene,
        ground,
        [-BEND, -0.6, 0.0],
        [500.0, 1.0, 500.0],
        0.0,
    );
    // One flat asphalt yard holds the whole course.
    place(
        &mut scene,
        asphalt,
        [-BEND, -0.09, 0.0],
        [100.0, 0.2, 200.0],
        0.0,
    );

    // Edge lines of a 10 m wide loop.
    for edge in [-5.0, 5.0] {
        for x in [edge, -2.0 * BEND + edge] {
            place(
                &mut scene,
                paint,
                [x, 0.015, 0.0],
                [0.15, 0.01, STRAIGHT as f32 * 2.0],
                0.0,
            );
        }
        let radius = BEND + edge;
        let pieces = 36;
        for end in [-1.0, 1.0] {
            for i in 0..pieces {
                let angle = std::f64::consts::PI * (f64::from(i) + 0.5) / f64::from(pieces);
                let centre = [
                    -BEND + radius * angle.cos(),
                    0.015,
                    end * (STRAIGHT + radius * angle.sin()),
                ];
                let length = (radius * std::f64::consts::PI / f64::from(pieces)) as f32 + 0.05;
                place(&mut scene, paint, centre, [0.15, 0.01, length], end * angle);
            }
        }
    }

    // Bus bay on the east straight.
    for z in [-36.0, -18.0] {
        place(&mut scene, yellow, [3.3, 0.02, z], [3.0, 0.01, 0.2], 0.0);
    }
    place(
        &mut scene,
        yellow,
        [1.8, 0.02, -27.0],
        [0.2, 0.01, 18.0],
        0.0,
    );
    place(&mut scene, white, [6.6, 1.3, -27.0], [1.4, 2.6, 4.0], 0.0);
    obstacles.push(Obstacle {
        x: 6.6,
        z: -27.0,
        half: (0.7, 2.0),
        angle: 0.0,
    });

    // Slalom cones on the west straight.
    for i in -3..=3 {
        let z = f64::from(i) * 16.0;
        place(
            &mut scene,
            cone,
            [-2.0 * BEND, 0.4, z],
            [0.45, 0.8, 0.45],
            0.0,
        );
        obstacles.push(Obstacle {
            x: -2.0 * BEND,
            z,
            half: (0.22, 0.22),
            angle: 0.0,
        });
    }

    // Walls around the yard.
    for (x, z, half_x, half_z) in [
        (-BEND, -100.0, 50.0, 0.4),
        (-BEND, 100.0, 50.0, 0.4),
        (-BEND - 50.0, 0.0, 0.4, 100.0),
        (-BEND + 50.0, 0.0, 0.4, 100.0),
    ] {
        let size = [half_x as f32 * 2.0, 1.2, half_z as f32 * 2.0];
        place(&mut scene, wall, [x, 0.6, z], size, 0.0);
        obstacles.push(Obstacle {
            x,
            z,
            half: (half_x, half_z),
            angle: 0.0,
        });
    }

    // Buildings outside the walls, to give a sense of speed and scale.
    for i in -6..=6_i32 {
        for (side, mesh) in [(-1.0, ochre), (1.0, white)] {
            let height = 6.0 + f64::from((i * 7).rem_euclid(5)) * 2.0;
            let centre = [-BEND + side * 62.0, height / 2.0 - 0.1, f64::from(i) * 16.0];
            place(&mut scene, mesh, centre, [8.0, height as f32, 12.0], 0.0);
        }
    }
    (scene, obstacles)
}
