//! Range-Doppler geometry on the WGS84 ellipsoid.

use suelovivo_types::{Dem, RadarGeometry, SPEED_OF_LIGHT, StateVector};

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);

pub type Vec3 = [f64; 3];

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn scale(a: Vec3, k: f64) -> Vec3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn norm(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

/// Latitude and longitude in degrees and ellipsoidal height in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geodetic {
    pub lat: f64,
    pub lon: f64,
    pub height: f64,
}

pub fn to_ecef(p: Geodetic) -> Vec3 {
    let (lat, lon) = (p.lat.to_radians(), p.lon.to_radians());
    let (s, c) = (libm::sin(lat), libm::cos(lat));
    let n = A / (1.0 - E2 * s * s).sqrt();
    [
        (n + p.height) * c * libm::cos(lon),
        (n + p.height) * c * libm::sin(lon),
        (n * (1.0 - E2) + p.height) * s,
    ]
}

/// Valid away from the poles.
pub fn to_geodetic(x: Vec3) -> Geodetic {
    let r = libm::hypot(x[0], x[1]);
    let mut lat = libm::atan2(x[2], r * (1.0 - E2));
    let mut height = 0.0;
    for _ in 0..6 {
        let s = libm::sin(lat);
        let n = A / (1.0 - E2 * s * s).sqrt();
        height = r / libm::cos(lat) - n;
        lat = libm::atan2(x[2], r * (1.0 - E2 * n / (n + height)));
    }
    Geodetic {
        lat: lat.to_degrees(),
        lon: libm::atan2(x[1], x[0]).to_degrees(),
        height,
    }
}

/// Position, velocity and acceleration by cubic Hermite interpolation between
/// state vectors. Times outside the vectors extrapolate the end segment.
pub fn orbit_at(orbit: &[StateVector], t: f64) -> (Vec3, Vec3, Vec3) {
    assert!(orbit.len() >= 2, "an orbit needs two state vectors");
    let i = orbit
        .partition_point(|s| s.time <= t)
        .clamp(1, orbit.len() - 1);
    let (a, b) = (&orbit[i - 1], &orbit[i]);
    let h = b.time - a.time;
    let u = (t - a.time) / h;
    let (mut p, mut v, mut acc) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    for k in 0..3 {
        let c0 = a.position[k];
        let c1 = a.velocity[k] * h;
        let d = b.position[k] - a.position[k];
        let e = b.velocity[k] * h;
        let c2 = 3.0 * d - 2.0 * c1 - e;
        let c3 = -2.0 * d + c1 + e;
        p[k] = c0 + u * (c1 + u * (c2 + u * c3));
        v[k] = (c1 + u * (2.0 * c2 + u * 3.0 * c3)) / h;
        acc[k] = (2.0 * c2 + u * 6.0 * c3) / (h * h);
    }
    (p, v, acc)
}

/// Zero-Doppler time and slant range of a ground point, starting from `guess`.
pub fn geo_to_radar(orbit: &[StateVector], target: Vec3, guess: f64) -> Option<(f64, f64)> {
    let mut t = guess;
    for _ in 0..30 {
        let (p, v, a) = orbit_at(orbit, t);
        let los = sub(target, p);
        let step = dot(los, v) / (dot(los, a) - dot(v, v));
        t -= step;
        // Times are seconds from a distant epoch, so the last digits of `t` set
        // how small a step can get.
        if step.abs() < (8.0 * f64::EPSILON * t.abs()).max(1e-10) {
            return Some((t, norm(sub(target, orbit_at(orbit, t).0))));
        }
    }
    None
}

/// The point at `height(lat, lon)` seen to the right at time `t` and slant
/// range `range`. `None` if the sphere of that range misses the surface or the
/// terrain iteration does not settle (layover).
pub fn radar_to_geo(
    orbit: &[StateVector],
    t: f64,
    range: f64,
    height: impl Fn(f64, f64) -> Option<f64>,
) -> Option<Geodetic> {
    let (s, v, _) = orbit_at(orbit, t);
    let along = scale(v, 1.0 / norm(v));
    let down = scale(s, -1.0 / norm(s));
    let down = sub(down, scale(along, dot(down, along)));
    let down = scale(down, 1.0 / norm(down));
    let right = cross(along, scale(down, -1.0));
    let point = |angle: f64| {
        let (sn, cs) = (libm::sin(angle), libm::cos(angle));
        let mut x = [0.0; 3];
        for k in 0..3 {
            x[k] = s[k] + range * (cs * down[k] + sn * right[k]);
        }
        to_geodetic(x)
    };
    let mut h = 0.0;
    let mut angle = 0.6;
    let mut previous: Option<(f64, f64)> = None;
    for _ in 0..40 {
        // Secant search for the look angle that lands at height `h`.
        let (mut a0, mut a1) = (angle, angle + 1e-4);
        let mut f0 = point(a0).height - h;
        for _ in 0..30 {
            let f1 = point(a1).height - h;
            if f1.abs() < 1e-5 || f1 == f0 {
                break;
            }
            let next = a1 - f1 * (a1 - a0) / (f1 - f0);
            (a0, f0, a1) = (a1, f1, next.clamp(0.0, 1.4));
        }
        angle = a1;
        let p = point(angle);
        if (p.height - h).abs() > 1e-3 {
            return None;
        }
        let ground = height(p.lat, p.lon)?;
        if (ground - p.height).abs() < 1e-3 {
            return Some(p);
        }
        // Secant on the height: on slopes facing the radar the plain iteration
        // `h = ground` converges very slowly or not at all.
        let miss = ground - p.height;
        let next = match previous {
            Some((h0, m0)) if m0 != miss => h - miss * (h - h0) / (miss - m0),
            _ => h + 0.5 * miss,
        };
        previous = Some((h, miss));
        h = next.clamp(-500.0, 9000.0);
    }
    None
}

/// Height of the highest ground, m, assumed when looking past a swath for
/// terrain that folds into it.
const HIGHEST: f64 = 7000.0;

/// Slant ranges at time `t` that the terrain returns from more than one place
/// (layover), as sorted disjoint intervals in m. The ground is walked along the
/// zero-Doppler line in `step` metres, far enough past `near` and `far` for high
/// ground to fold back between them. Unknown terrain is skipped, so a fold
/// whose other side lies outside `dem` goes unseen. `None` if the ends of the
/// swath cannot be placed on the ground.
pub fn layover(
    orbit: &[StateVector],
    t: f64,
    near: f64,
    far: f64,
    dem: &Dem,
    step: f64,
) -> Option<Vec<(f64, f64)>> {
    let a = radar_to_geo(orbit, t, near, |_, _| Some(0.0))?;
    let b = radar_to_geo(orbit, t, far, |_, _| Some(0.0))?;
    let satellite = orbit_at(orbit, t).0;
    let length = norm(sub(to_ecef(b), to_ecef(a)));
    // Ground at height h is seen where ground h / tan(incidence) farther out
    // would be; incidence is above 29 degrees in every Sentinel-1 swath.
    let past = 1.8 * HIGHEST / length;
    let count = (length * (1.0 + 2.0 * past) / step).ceil() as usize;
    let ranges: Vec<f64> = (0..=count)
        .filter_map(|k| {
            let u = -past + (1.0 + 2.0 * past) * k as f64 / count as f64;
            let (lat, lon) = (a.lat + u * (b.lat - a.lat), a.lon + u * (b.lon - a.lon));
            let height = dem_height(dem, lat, lon)?;
            Some(norm(sub(satellite, to_ecef(Geodetic { lat, lon, height }))))
        })
        .collect();
    Some(folds(&ranges))
}

/// The values a path along `ranges` visits more than once: wherever it steps
/// back, from the lowest value still to come to the highest already reached.
fn folds(ranges: &[f64]) -> Vec<(f64, f64)> {
    let mut lowest = ranges.to_vec();
    for k in (1..lowest.len()).rev() {
        lowest[k - 1] = lowest[k - 1].min(lowest[k]);
    }
    let mut highest = f64::NEG_INFINITY;
    let mut out: Vec<(f64, f64)> = Vec::new();
    for k in 1..ranges.len() {
        highest = highest.max(ranges[k - 1]);
        if ranges[k] < ranges[k - 1] {
            // Both bounds only grow along the path, so intervals arrive sorted.
            match out.last_mut() {
                Some(last) if lowest[k] <= last.1 => last.1 = highest,
                _ => out.push((lowest[k], highest)),
            }
        }
    }
    out
}

/// Bilinear terrain height, `None` outside the grid.
pub fn dem_height(dem: &Dem, lat: f64, lon: f64) -> Option<f64> {
    let y = (dem.north - lat) / dem.lat_step;
    let x = (lon - dem.west) / dem.lon_step;
    let (w, h) = (dem.height.width, dem.height.height);
    if w < 2 || h < 2 {
        return None;
    }
    if !(x >= 0.0 && y >= 0.0 && x <= (w - 1) as f64 && y <= (h - 1) as f64) {
        return None;
    }
    let (i, j) = ((x as usize).min(w - 2), (y as usize).min(h - 2));
    let (fx, fy) = (x - i as f64, y - j as f64);
    let at = |i: usize, j: usize| f64::from(dem.height.data[j * w + i]);
    let top = at(i, j) * (1.0 - fx) + at(i + 1, j) * fx;
    let bottom = at(i, j + 1) * (1.0 - fx) + at(i + 1, j + 1) * fx;
    Some(top * (1.0 - fy) + bottom * fy).filter(|v| v.is_finite())
}

/// Azimuth time and slant range of a fractional pixel.
pub fn pixel_to_radar(g: &RadarGeometry, line: f64, sample: f64) -> (f64, f64) {
    (
        g.first_line_time + line * g.line_interval,
        g.near_range + sample * g.range_spacing,
    )
}

pub fn radar_to_pixel(g: &RadarGeometry, time: f64, range: f64) -> (f64, f64) {
    (
        (time - g.first_line_time) / g.line_interval,
        (range - g.near_range) / g.range_spacing,
    )
}

/// Two-way travel time of a slant range.
pub fn range_time(range: f64) -> f64 {
    2.0 * range / SPEED_OF_LIGHT
}
