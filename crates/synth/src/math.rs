//! Vectors, deterministic random numbers and the WGS84 ellipsoid.
//!
//! Deliberately private: the truth must not share geometry code with what it is
//! used to judge. All transcendentals come from `libm`, so native and wasm
//! builds produce the same bits.

pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn norm(a: V3) -> f64 {
    libm::sqrt(dot(a, a))
}

pub fn unit(a: V3) -> V3 {
    scale(a, 1.0 / norm(a))
}

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);

pub fn to_ecef(lat: f64, lon: f64, h: f64) -> V3 {
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    let (s, c) = (libm::sin(lat), libm::cos(lat));
    let n = A / libm::sqrt(1.0 - E2 * s * s);
    [
        (n + h) * c * libm::cos(lon),
        (n + h) * c * libm::sin(lon),
        (n * (1.0 - E2) + h) * s,
    ]
}

/// Latitude and longitude in degrees and height in metres.
pub fn to_geodetic(p: V3) -> (f64, f64, f64) {
    let horizontal = libm::hypot(p[0], p[1]);
    let mut lat = libm::atan2(p[2], horizontal * (1.0 - E2));
    let mut n = A;
    for _ in 0..5 {
        let s = libm::sin(lat);
        n = A / libm::sqrt(1.0 - E2 * s * s);
        lat = libm::atan2(p[2] + E2 * n * s, horizontal);
    }
    let height = horizontal / libm::cos(lat) - n;
    (
        lat.to_degrees(),
        libm::atan2(p[1], p[0]).to_degrees(),
        height,
    )
}

/// Unit east, north and up at a geodetic position.
pub fn enu(lat: f64, lon: f64) -> [V3; 3] {
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    let (sp, cp) = (libm::sin(lat), libm::cos(lat));
    let (sl, cl) = (libm::sin(lon), libm::cos(lon));
    [
        [-sl, cl, 0.0],
        [-sp * cl, -sp * sl, cp],
        [cp * cl, cp * sl, sp],
    ]
}

/// A counter-based generator: any draw can be made in any order, on any thread.
#[derive(Clone, Copy)]
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64, stream: u64, index: u64) -> Self {
        let mut r = Self(seed);
        r.0 = r.next() ^ stream;
        r.0 = r.next() ^ index;
        r
    }

    /// SplitMix64.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform in (0, 1).
    pub fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// A circular complex Gaussian with unit mean power.
    pub fn complex_gaussian(&mut self) -> (f64, f64) {
        let r = libm::sqrt(-libm::log(self.uniform()));
        let a = std::f64::consts::TAU * self.uniform();
        (r * libm::cos(a), r * libm::sin(a))
    }
}
