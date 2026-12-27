//! The sky computed from how air scatters sunlight: Rayleigh scattering makes
//! it blue, Mie scattering gives the haze and the glow around the sun. The
//! result goes into a small table that the shaders read, so it costs little
//! even on a weak graphics card.

use glam::Vec3;

/// Columns: angle from the sun's bearing, 0 to 180 degrees.
pub const WIDTH: u32 = 64;
/// Rows: angle above the horizon, denser near the horizon.
pub const HEIGHT: u32 = 48;

const PLANET: f32 = 6360.0e3;
const TOP: f32 = 6420.0e3;
const RAYLEIGH: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const RAYLEIGH_HEIGHT: f32 = 8.0e3;
const MIE: f32 = 8.0e-6;
const MIE_HEIGHT: f32 = 1.2e3;
/// Sunlight above the air, on the scale the scene is exposed for.
const SUN: f32 = 16.0;
const EYE: Vec3 = Vec3::new(0.0, PLANET + 50.0, 0.0);

/// Mohammedia, and the sun as in mid April.
const LATITUDE: f32 = 33.69;
const DECLINATION: f32 = 10.0;
/// Clock time, in hours, when the sun is highest.
const NOON: f64 = 12.5;

/// Towards the sun at `clock` seconds after midnight: x east, y up, z south.
pub fn sun_direction(clock: f64) -> Vec3 {
    let hour = (((clock / 3600.0 - NOON) * 15.0) as f32).to_radians();
    let (lat, dec) = (LATITUDE.to_radians(), DECLINATION.to_radians());
    let up = lat.sin() * dec.sin() + lat.cos() * dec.cos() * hour.cos();
    let east = -dec.cos() * hour.sin();
    let north = lat.cos() * dec.sin() - lat.sin() * dec.cos() * hour.cos();
    Vec3::new(east, up, -north).normalize()
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance along the ray to where it leaves the air.
fn to_top(origin: Vec3, dir: Vec3) -> f32 {
    let b = origin.dot(dir);
    let c = origin.length_squared() - TOP * TOP;
    -b + (b * b - c).max(0.0).sqrt()
}

/// Amount of air of both kinds between `origin` and space, or `None` when the
/// planet is in the way.
fn depth_to_space(origin: Vec3, dir: Vec3, steps: u32) -> Option<(f32, f32)> {
    let step = to_top(origin, dir) / steps as f32;
    let (mut rayleigh, mut mie) = (0.0, 0.0);
    for i in 0..steps {
        let height = (origin + dir * (step * (i as f32 + 0.5))).length() - PLANET;
        if height < 0.0 {
            return None;
        }
        rayleigh += (-height / RAYLEIGH_HEIGHT).exp() * step;
        mie += (-height / MIE_HEIGHT).exp() * step;
    }
    Some((rayleigh, mie))
}

fn attenuation(rayleigh: f32, mie: f32) -> Vec3 {
    let tau = RAYLEIGH * rayleigh + Vec3::splat(MIE * 1.1 * mie);
    Vec3::new((-tau.x).exp(), (-tau.y).exp(), (-tau.z).exp())
}

/// Light arriving from `dir`, without the sun's disc.
pub fn radiance(dir: Vec3, sun: Vec3) -> Vec3 {
    const STEPS: u32 = 16;
    let length = to_top(EYE, dir);
    let mu = dir.dot(sun);
    let rayleigh_phase = 3.0 / (16.0 * std::f32::consts::PI) * (1.0 + mu * mu);
    let g: f32 = 0.76;
    let mie_phase = 3.0 / (8.0 * std::f32::consts::PI) * ((1.0 - g * g) * (1.0 + mu * mu))
        / ((2.0 + g * g) * (1.0 + g * g - 2.0 * g * mu).powf(1.5));
    let (mut rayleigh_sum, mut mie_sum) = (Vec3::ZERO, Vec3::ZERO);
    let (mut depth_r, mut depth_m, mut walked) = (0.0, 0.0, 0.0);
    for i in 0..STEPS {
        // Short steps near the eye, where the air is thickest.
        let next = length * ((i + 1) as f32 / STEPS as f32).powi(2);
        let step = next - walked;
        let point = EYE + dir * (walked + step / 2.0);
        walked = next;
        let height = point.length() - PLANET;
        let r = (-height / RAYLEIGH_HEIGHT).exp() * step;
        let m = (-height / MIE_HEIGHT).exp() * step;
        depth_r += r;
        depth_m += m;
        if let Some((sun_r, sun_m)) = depth_to_space(point, sun, 8) {
            let through = attenuation(depth_r + sun_r, depth_m + sun_m);
            rayleigh_sum += through * r;
            mie_sum += through * m;
        }
    }
    let single = rayleigh_sum * RAYLEIGH * rayleigh_phase + mie_sum * MIE * mie_phase;
    // Light scattered more than once, roughly: it keeps twilight from going black.
    let many = RAYLEIGH * depth_r.min(30.0e3) * 0.004 * smooth(-0.15, 0.4, sun.y);
    let night = Vec3::new(0.004, 0.007, 0.018);
    single * SUN + many + night
}

/// Everything the shaders need to know about the sky at one moment.
pub struct Sky {
    /// Towards the sun, also when it is below the horizon.
    pub sun: Vec3,
    /// Towards whatever lights the scene: the sun, or the moon at night.
    pub light: Vec3,
    pub light_color: Vec3,
    /// Light from above and light bounced off the ground.
    pub ambient_up: Vec3,
    pub ambient_down: Vec3,
    pub exposure: f32,
    /// 1 at night, 0 by day.
    pub night: f32,
    /// 1 when the sun is low and the light golden.
    pub golden: f32,
    /// [`WIDTH`] by [`HEIGHT`] radiance values, row by row from the horizon.
    pub table: Vec<Vec3>,
}

pub fn sky(clock: f64) -> Sky {
    let sun = sun_direction(clock);
    let bearing = Vec3::new(sun.x, 0.0, sun.z).normalize_or(Vec3::X);
    let side = Vec3::new(-bearing.z, 0.0, bearing.x);
    let mut table = Vec::with_capacity((WIDTH * HEIGHT) as usize);
    let (mut up, mut weight) = (Vec3::ZERO, 0.0);
    for row in 0..HEIGHT {
        let v = (row as f32 + 0.5) / HEIGHT as f32;
        let elevation = v * v * std::f32::consts::FRAC_PI_2;
        for column in 0..WIDTH {
            let azimuth = (column as f32 + 0.5) / WIDTH as f32 * std::f32::consts::PI;
            let flat = bearing * azimuth.cos() + side * azimuth.sin();
            let dir = flat * elevation.cos() + Vec3::Y * elevation.sin();
            let color = radiance(dir, sun);
            // Solid angle times the cosine to a flat surface.
            let w = elevation.cos() * elevation.sin() * v;
            up += color * w;
            weight += w;
            table.push(color);
        }
    }
    // Part of it greyed: walls around throw warmer light back into shadows.
    let up = up / weight;
    let ambient_up = up.lerp(Vec3::splat(up.element_sum() / 3.0), 0.35) * 1.4;

    let day = smooth(-0.04, 0.06, sun.y);
    let moon = 1.0 - smooth(-0.12, -0.04, sun.y);
    let through = depth_to_space(
        EYE,
        Vec3::new(sun.x, sun.y.max(0.02), sun.z).normalize(),
        32,
    )
    .map_or(Vec3::ZERO, |(r, m)| attenuation(r, m));
    let (light, light_color) = if sun.y > -0.04 {
        // Kept a little above the horizon so that shadows stay sensible.
        let light = Vec3::new(sun.x, sun.y.max(0.06), sun.z).normalize();
        (light, through * 4.6 * day)
    } else {
        let light = Vec3::new(-0.3, 0.8, 0.5).normalize();
        (light, Vec3::new(0.05, 0.07, 0.13) * moon)
    };
    let night = 1.0 - smooth(-0.10, 0.08, sun.y);
    let ground = Vec3::new(0.30, 0.23, 0.16);
    Sky {
        sun,
        light,
        light_color,
        ambient_up: ambient_up + Vec3::new(0.012, 0.016, 0.028) * night,
        ambient_down: (light_color * light.y.max(0.0) * 0.35 + ambient_up) * ground,
        exposure: 1.0 + 0.9 * (1.0 - smooth(0.0, 0.45, sun.y)),
        night,
        golden: day * (1.0 - smooth(0.05, 0.45, sun.y)),
        table,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sun_rises_in_the_east_and_stands_south_at_noon() {
        let morning = sun_direction(7.0 * 3600.0);
        assert!(morning.x > 0.8 && morning.y > 0.0);
        let noon = sun_direction(12.5 * 3600.0);
        assert!(noon.z > 0.0 && noon.y > 0.85);
        assert!(sun_direction(0.0).y < -0.5);
    }

    #[test]
    fn blue_at_noon_red_at_sunset_dark_at_night() {
        let noon = radiance(Vec3::Y, sun_direction(12.5 * 3600.0));
        assert!(noon.z > 2.0 * noon.x);
        let low = sky(6.3 * 3600.0);
        assert!(low.light_color.x > 1.5 * low.light_color.z);
        let night = sky(0.0);
        assert!(night.night > 0.99 && night.ambient_up.length() < 0.1);
        assert!(
            night
                .table
                .iter()
                .all(|c| c.is_finite() && c.min_element() >= 0.0)
        );
    }
}
