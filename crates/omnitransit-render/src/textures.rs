//! Textures painted by code, so the town needs no image files. All of them
//! repeat without seams.

use crate::scene::Texture;

fn hash(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x
        .wrapping_mul(0x8DA6_B343)
        .wrapping_add(y.wrapping_mul(0xD816_3841))
        .wrapping_add(seed.wrapping_mul(0xCB1A_B31F));
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Smooth noise in `0..1` with `cells` blobs across the unit square.
fn noise(u: f32, v: f32, cells: u32, seed: u32) -> f32 {
    let (x, y) = (u * cells as f32, v * cells as f32);
    let (i, j) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (smooth(x - i), smooth(y - j));
    let at = |a: u32, b: u32| hash((i as u32 + a) % cells, (j as u32 + b) % cells, seed);
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * s;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * s;
    low + (high - low) * t
}

/// Calls `paint` for every pixel with its place in `0..1`, v downwards.
fn paint(size: u32, paint: impl Fn(f32, f32) -> [f32; 4]) -> Texture {
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let colour = paint(
                (x as f32 + 0.5) / size as f32,
                (y as f32 + 0.5) / size as f32,
            );
            rgba.extend(colour.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
        }
    }
    Texture {
        width: size,
        height: size,
        rgba,
        linear: false,
    }
}

/// A surface map from the height in metres, roughness and ambient light at
/// every place of a texture that covers `metres`.
fn surface(size: u32, metres: (f32, f32), at: impl Fn(f32, f32) -> (f32, f32, f32)) -> Texture {
    let step = 1.0 / size as f32;
    let mut map = paint(size, |u, v| {
        let height = |du: f32, dv: f32| at((u + du).rem_euclid(1.0), (v + dv).rem_euclid(1.0)).0;
        let slope_u = (height(step, 0.0) - height(-step, 0.0)) / (2.0 * step * metres.0);
        let slope_v = (height(0.0, step) - height(0.0, -step)) / (2.0 * step * metres.1);
        let (x, y) = (-slope_u.clamp(-2.0, 2.0), -slope_v.clamp(-2.0, 2.0));
        let length = (x * x + y * y + 1.0).sqrt();
        let (_, roughness, open) = at(u, v);
        [
            x / length * 0.5 + 0.5,
            y / length * 0.5 + 0.5,
            roughness,
            open,
        ]
    });
    map.linear = true;
    map
}

pub fn asphalt_surface() -> Texture {
    surface(256, (4.0, 4.0), |u, v| {
        let stone = noise(u, v, 128, 1);
        // Smoother where wheels and weather have polished it.
        let worn = noise(u, v, 6, 2);
        (stone * 0.005, 1.0 - 0.30 * worn, 0.88 + 0.12 * stone)
    })
}

pub fn paving_surface() -> Texture {
    surface(256, (1.6, 1.6), |u, v| {
        let (x, y) = (u * 4.0, v * 4.0);
        let joint = x.fract() < 0.06 || y.fract() < 0.06;
        let slab = hash(x as u32, y as u32, 3);
        let grain = noise(u, v, 64, 4);
        if joint {
            (-0.008, 1.0, 0.6)
        } else {
            (grain * 0.002 + slab * 0.003, 0.7 + 0.3 * slab, 1.0)
        }
    })
}

pub fn ground_surface() -> Texture {
    surface(256, (16.0, 16.0), |u, v| {
        let lump = noise(u, v, 24, 6);
        let stone = noise(u, v, 96, 7);
        (lump * 0.035 + stone * 0.015, 1.0, 0.82 + 0.18 * lump)
    })
}

pub fn leaves_surface() -> Texture {
    surface(128, (1.5, 1.5), |u, v| {
        let leaf = noise(u, v, 16, 9);
        (leaf * 0.09, 0.9, 0.55 + 0.45 * leaf)
    })
}

pub fn roof_surface() -> Texture {
    surface(128, (4.0, 4.0), |u, v| {
        let grain = noise(u, v, 64, 11);
        (grain * 0.012, 0.8 + 0.2 * noise(u, v, 5, 10), 1.0)
    })
}

fn render_at(u: f32, v: f32) -> f32 {
    noise(u, v, 48, 13) * 0.003 + noise(u, v, 12, 14) * 0.004
}

pub fn plaster_surface() -> Texture {
    surface(128, (3.0, 3.0), |u, v| (render_at(u, v), 1.0, 1.0))
}

/// Recessed windows and balcony bars, matching [`upper_floor`].
pub fn upper_floor_surface(style: u8) -> Texture {
    surface(128, (3.2, 3.0), move |u, v| {
        let (x, y) = (u * 3.2, v * 3.0);
        let inside = |x0: f32, x1: f32, y0: f32, y1: f32| x >= x0 && x < x1 && y >= y0 && y < y1;
        let wall = (render_at(u, v), 1.0, 1.0);
        match style {
            0 => {
                if inside(1.0, 2.2, 0.65, 2.05) {
                    let slat = if y < 1.1 {
                        (y * 14.0).fract() * 0.02
                    } else {
                        0.0
                    };
                    let frame = (x - 1.6).abs() < 0.04 || !(1.07..=2.13).contains(&x);
                    let shade = if y < 0.8 { 0.6 } else { 0.9 };
                    (-0.14 + slat + if frame { 0.03 } else { 0.0 }, 0.9, shade)
                } else if inside(0.9, 2.3, 2.05, 2.26) || inside(0.92, 2.28, 0.55, 0.65) {
                    (0.05, 0.9, 1.0)
                } else {
                    wall
                }
            }
            _ => {
                let railed = x > 0.35 && x < 2.85;
                let rail = railed && (1.75..1.82).contains(&y);
                let bar = railed && (1.75..2.75).contains(&y) && (x * 6.0).fract() < 0.16;
                if rail || bar {
                    (0.06, 0.55, 1.0)
                } else if y >= 2.75 {
                    (0.14, 0.9, if y < 2.88 { 1.0 } else { 0.55 })
                } else if inside(0.95, 2.25, 0.55, 2.75) {
                    (-0.14, 0.9, if y < 0.75 { 0.6 } else { 0.9 })
                } else {
                    wall
                }
            }
        }
    })
}

/// Shutters and doors, matching [`ground_floor`].
pub fn ground_floor_surface(style: u8) -> Texture {
    surface(128, (3.2, 3.2), move |u, v| {
        let (x, y) = (u * 3.2, v * 3.2);
        let inside = |x0: f32, x1: f32, y0: f32, y1: f32| x >= x0 && x < x1 && y >= y0 && y < y1;
        let wall = (render_at(u, v), 1.0, 1.0);
        match style {
            0 => {
                if inside(0.3, 2.9, 0.35, 0.8) {
                    (0.06, 0.5, 1.0)
                } else if inside(0.35, 2.85, 0.9, 2.95) {
                    if y < 1.7 {
                        (-0.06 + (y * 9.0).fract() * 0.025, 0.45, 0.9)
                    } else {
                        (-0.18, 0.9, 0.7)
                    }
                } else {
                    wall
                }
            }
            _ => {
                if inside(0.4, 1.4, 0.8, 3.2) {
                    let panel = (x - 0.9).abs() < 0.32 && ((y - 1.35).abs() < 0.35 || y > 2.0);
                    (if panel { -0.09 } else { -0.07 }, 0.55, 0.85)
                } else if inside(1.9, 2.8, 1.1, 2.2) {
                    let bar = (x * 7.0).fract() < 0.18 || (y - 1.65).abs() < 0.03;
                    (if bar { -0.02 } else { -0.12 }, 0.7, 0.85)
                } else {
                    wall
                }
            }
        }
    })
}

fn grey(value: f32) -> [f32; 4] {
    [value, value, value, 1.0]
}

/// The average linear brightness, to keep a tint at its intended colour.
pub fn mean(texture: &Texture) -> f32 {
    let (pixels, _) = texture.rgba.as_chunks::<4>();
    let sum: f32 = pixels
        .iter()
        .map(|p| {
            let linear = |c: u8| (f32::from(c) / 255.0).powf(2.2);
            (linear(p[0]) + linear(p[1]) + linear(p[2])) / 3.0
        })
        .sum();
    sum / pixels.len() as f32
}

/// Grain and worn patches. Covers 4 m.
pub fn asphalt() -> Texture {
    paint(256, |u, v| {
        let grain = noise(u, v, 128, 1) - 0.5;
        let patch = noise(u, v, 6, 2) - 0.5;
        grey(0.74 + grain * 0.32 + patch * 0.12)
    })
}

/// Square paving slabs, four across. Covers 1.6 m.
pub fn paving() -> Texture {
    paint(128, |u, v| {
        let (x, y) = (u * 4.0, v * 4.0);
        let joint = x.fract() < 0.06 || y.fract() < 0.06;
        let slab = hash(x as u32, y as u32, 3) - 0.5;
        let grain = noise(u, v, 64, 4) - 0.5;
        grey(if joint { 0.55 } else { 0.82 + slab * 0.14 } + grain * 0.10)
    })
}

/// Blotchy earth or grass. Covers 16 m.
pub fn ground() -> Texture {
    paint(256, |u, v| {
        let blotch = noise(u, v, 4, 5) - 0.5;
        let tuft = noise(u, v, 24, 6) - 0.5;
        let grain = noise(u, v, 128, 7) - 0.5;
        grey(0.76 + blotch * 0.22 + tuft * 0.20 + grain * 0.18)
    })
}

/// Clumps of leaves. Covers 1.5 m.
pub fn leaves() -> Texture {
    paint(128, |u, v| {
        let clump = noise(u, v, 8, 8) - 0.5;
        let leaf = noise(u, v, 32, 9) - 0.5;
        grey(0.68 + clump * 0.45 + leaf * 0.5)
    })
}

/// Flat roof with stains. Covers 4 m.
pub fn roof() -> Texture {
    paint(128, |u, v| {
        let stain = noise(u, v, 5, 10) - 0.5;
        let grain = noise(u, v, 64, 11) - 0.5;
        grey(0.78 + stain * 0.28 + grain * 0.14)
    })
}

/// Rendered wall without openings. Covers 3 m.
pub fn plaster() -> Texture {
    paint(128, |u, v| grey(plaster_at(u, v)))
}

fn plaster_at(u: f32, v: f32) -> f32 {
    0.92 + (noise(u, v, 6, 12) - 0.5) * 0.08 + (noise(u, v, 48, 13) - 0.5) * 0.06
}

/// Dark glass with a lighter top. Alpha 0 makes it shiny.
fn glass(v: f32, top: f32) -> [f32; 4] {
    let light = (1.0 - (v - top) * 2.0).clamp(0.0, 1.0) * 0.14;
    [0.20 + light, 0.26 + light, 0.33 + light, 0.0]
}

/// One upper floor of one bay: 3.2 m wide and 3 m high.
pub fn upper_floor(style: u8) -> Texture {
    paint(128, move |u, v| {
        let (x, y) = (u * 3.2, v * 3.0);
        let wall = plaster_at(u, v);
        let inside = |x0: f32, x1: f32, y0: f32, y1: f32| x >= x0 && x < x1 && y >= y0 && y < y1;
        match style {
            // A two-leaf window, the upper part behind a shutter.
            0 => {
                if inside(1.0, 2.2, 0.65, 2.05) {
                    if y < 1.1 {
                        grey(if (y * 14.0).fract() < 0.3 { 0.45 } else { 0.62 })
                    } else if (x - 1.6).abs() < 0.04 || !(1.07..=2.13).contains(&x) || y > 1.98 {
                        grey(0.97)
                    } else {
                        glass(v, 0.37)
                    }
                } else if inside(0.9, 2.3, 2.05, 2.17) {
                    grey(1.0)
                } else if inside(0.9, 2.3, 2.17, 2.26) || inside(0.92, 2.28, 0.55, 0.65) {
                    grey(0.62)
                } else {
                    grey(wall)
                }
            }
            // A balcony door behind iron bars, over the floor slab.
            _ => {
                let railed = x > 0.35 && x < 2.85;
                let rail = railed && (1.75..1.82).contains(&y);
                let bar = railed && (1.75..2.75).contains(&y) && (x * 6.0).fract() < 0.16;
                if rail || bar {
                    grey(0.18)
                } else if y >= 2.75 {
                    grey(if y < 2.88 { 0.98 } else { 0.55 })
                } else if inside(0.95, 2.25, 0.55, 2.75) {
                    if (x - 1.6).abs() < 0.05 || !(1.04..=2.16).contains(&x) || y < 0.66 {
                        grey(0.55)
                    } else {
                        glass(v, 0.2)
                    }
                } else {
                    grey(wall)
                }
            }
        }
    })
}

/// The ground floor of one bay: 3.2 m wide and 3.2 m high.
pub fn ground_floor(style: u8) -> Texture {
    paint(128, move |u, v| {
        let (x, y) = (u * 3.2, v * 3.2);
        let wall = if y > 2.85 { 0.55 } else { plaster_at(u, v) };
        let inside = |x0: f32, x1: f32, y0: f32, y1: f32| x >= x0 && x < x1 && y >= y0 && y < y1;
        match style {
            // A shop with its sign and a half-raised shutter.
            0 => {
                if inside(0.3, 2.9, 0.35, 0.8) {
                    [0.30, 0.42, 0.55, 1.0]
                } else if inside(0.35, 2.85, 0.9, 2.95) {
                    if y < 1.7 {
                        grey(if (y * 9.0).fract() < 0.25 { 0.38 } else { 0.56 })
                    } else {
                        glass(v, 0.53)
                    }
                } else {
                    grey(wall)
                }
            }
            // A wooden door and a barred window.
            _ => {
                if inside(0.4, 1.4, 0.8, 3.2) {
                    let panel = (x - 0.9).abs() < 0.32 && ((y - 1.35).abs() < 0.35 || y > 2.0);
                    let shade = if panel { 0.8 } else { 1.0 };
                    [0.45 * shade, 0.27 * shade, 0.16 * shade, 1.0]
                } else if inside(1.9, 2.8, 1.1, 2.2) {
                    if (x * 7.0).fract() < 0.18 || (y - 1.65).abs() < 0.03 {
                        grey(0.20)
                    } else {
                        glass(v, 0.34)
                    }
                } else {
                    grey(wall)
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painted_textures_are_square_and_glass_is_marked() {
        let t = upper_floor(0);
        assert_eq!(t.rgba.len(), (t.width * t.height * 4) as usize);
        assert!(t.rgba.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
        assert!(mean(&asphalt()) > 0.3);
    }

    #[test]
    fn surface_maps_lean_at_edges_and_stay_flat_on_the_wall() {
        let map = upper_floor_surface(0);
        assert!(map.linear);
        let at = |x: u32, y: u32| &map.rgba[((y * map.width + x) * 4) as usize..][..2];
        // A plain piece of wall, then the left edge of the window.
        assert!(at(10, 100)[0].abs_diff(128) < 40);
        assert!(at(40, 70)[0].abs_diff(128) > 40);
    }
}
