//! WGS84 to metres and back. Trigonometry goes through `libm`, so native and
//! WebAssembly builds agree bit for bit.

use libm::{atan2, atanh, cos, cosh, sin, sinh, sqrt};

const A: f64 = 6_378_137.0;
const F: f64 = 1.0 / 298.257_223_563;
const E2: f64 = F * (2.0 - F);

/// A flat plane touching the ellipsoid at `(lon0, lat0)`, `x` east and `y`
/// north in metres. Meant for domains of a few tens of kilometres: the scale
/// error east-west grows as `tan(lat0) * y / 6.4e6`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalPlane {
    pub lon0: f64,
    pub lat0: f64,
    metres_per_degree_lon: f64,
    metres_per_degree_lat: f64,
}

impl LocalPlane {
    pub fn new(lon0: f64, lat0: f64) -> Self {
        let phi = lat0.to_radians();
        let w2 = 1.0 - E2 * sin(phi) * sin(phi);
        let prime_vertical = A / sqrt(w2);
        let meridional = A * (1.0 - E2) / (w2 * sqrt(w2));
        Self {
            lon0,
            lat0,
            metres_per_degree_lon: prime_vertical * cos(phi) * 1.0_f64.to_radians(),
            metres_per_degree_lat: meridional * 1.0_f64.to_radians(),
        }
    }

    pub fn forward(&self, lon: f64, lat: f64) -> (f64, f64) {
        (
            (lon - self.lon0) * self.metres_per_degree_lon,
            (lat - self.lat0) * self.metres_per_degree_lat,
        )
    }

    pub fn inverse(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.lon0 + x / self.metres_per_degree_lon,
            self.lat0 + y / self.metres_per_degree_lat,
        )
    }
}

/// Universal Transverse Mercator, by the Krüger series to fourth order in the
/// third flattening (sub-millimetre inside a zone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Utm {
    pub zone: u8,
    pub south: bool,
}

const K0: f64 = 0.9996;
const FALSE_EASTING: f64 = 500_000.0;
const FALSE_NORTHING_SOUTH: f64 = 10_000_000.0;
const N: f64 = F / (2.0 - F);

/// Radius of the sphere with the same meridian length.
const RECTIFYING: f64 = A / (1.0 + N) * (1.0 + N * N / 4.0 + N * N * N * N / 64.0);

const ALPHA: [f64; 4] = [
    N / 2.0 - 2.0 / 3.0 * N * N + 5.0 / 16.0 * N * N * N + 41.0 / 180.0 * N * N * N * N,
    13.0 / 48.0 * N * N - 3.0 / 5.0 * N * N * N + 557.0 / 1440.0 * N * N * N * N,
    61.0 / 240.0 * N * N * N - 103.0 / 140.0 * N * N * N * N,
    49561.0 / 161_280.0 * N * N * N * N,
];
const BETA: [f64; 4] = [
    N / 2.0 - 2.0 / 3.0 * N * N + 37.0 / 96.0 * N * N * N - 1.0 / 360.0 * N * N * N * N,
    1.0 / 48.0 * N * N + 1.0 / 15.0 * N * N * N - 437.0 / 1440.0 * N * N * N * N,
    17.0 / 480.0 * N * N * N - 37.0 / 840.0 * N * N * N * N,
    4397.0 / 161_280.0 * N * N * N * N,
];
const DELTA: [f64; 4] = [
    2.0 * N - 2.0 / 3.0 * N * N - 2.0 * N * N * N + 116.0 / 45.0 * N * N * N * N,
    7.0 / 3.0 * N * N - 8.0 / 5.0 * N * N * N - 227.0 / 45.0 * N * N * N * N,
    56.0 / 15.0 * N * N * N - 136.0 / 35.0 * N * N * N * N,
    4279.0 / 630.0 * N * N * N * N,
];

impl Utm {
    /// The standard zone of a point (the Norway and Svalbard exceptions are
    /// not applied).
    pub fn of(lon: f64, lat: f64) -> Self {
        let zone = (((lon + 180.0).rem_euclid(360.0) / 6.0) as u8).min(59) + 1;
        Self {
            zone,
            south: lat < 0.0,
        }
    }

    /// From the EPSG codes 32601-32660 and 32701-32760.
    pub fn from_epsg(code: u16) -> Option<Self> {
        let (zone, south) = match code {
            32601..=32660 => (code - 32600, false),
            32701..=32760 => (code - 32700, true),
            _ => return None,
        };
        Some(Self {
            zone: zone as u8,
            south,
        })
    }

    fn central_meridian(self) -> f64 {
        f64::from(self.zone) * 6.0 - 183.0
    }

    /// `(easting, northing)` in metres.
    pub fn forward(self, lon: f64, lat: f64) -> (f64, f64) {
        let phi = lat.to_radians();
        let dl = ((lon - self.central_meridian() + 180.0).rem_euclid(360.0) - 180.0).to_radians();
        let c = 2.0 * sqrt(N) / (1.0 + N);
        let t = sinh(atanh(sin(phi)) - c * atanh(c * sin(phi)));
        let xi = atan2(t, cos(dl));
        let eta = atanh(sin(dl) / sqrt(1.0 + t * t));
        let (mut x, mut y) = (eta, xi);
        for (j, a) in ALPHA.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            x += a * cos(k * xi) * sinh(k * eta);
            y += a * sin(k * xi) * cosh(k * eta);
        }
        let northing = if self.south {
            FALSE_NORTHING_SOUTH
        } else {
            0.0
        };
        (
            FALSE_EASTING + K0 * RECTIFYING * x,
            northing + K0 * RECTIFYING * y,
        )
    }

    /// `(lon, lat)` in degrees.
    pub fn inverse(self, easting: f64, northing: f64) -> (f64, f64) {
        let offset = if self.south {
            FALSE_NORTHING_SOUTH
        } else {
            0.0
        };
        let xi = (northing - offset) / (K0 * RECTIFYING);
        let eta = (easting - FALSE_EASTING) / (K0 * RECTIFYING);
        let (mut xp, mut ep) = (xi, eta);
        for (j, b) in BETA.iter().enumerate() {
            let k = 2.0 * (j + 1) as f64;
            xp -= b * sin(k * xi) * cosh(k * eta);
            ep -= b * cos(k * xi) * sinh(k * eta);
        }
        let chi = libm::asin(sin(xp) / cosh(ep));
        let mut phi = chi;
        for (j, d) in DELTA.iter().enumerate() {
            phi += d * sin(2.0 * (j + 1) as f64 * chi);
        }
        let dl = atan2(sinh(ep), cos(xp));
        (self.central_meridian() + dl.to_degrees(), phi.to_degrees())
    }
}
