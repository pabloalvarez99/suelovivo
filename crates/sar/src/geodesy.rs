//! WGS84 coordinates.

/// Semi-major axis, m.
pub const WGS84_A: f64 = 6_378_137.0;
/// Flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// Geodetic latitude and longitude (degrees) and ellipsoidal height (m) to
/// Earth-fixed Cartesian coordinates (m).
pub fn to_ecef(latitude: f64, longitude: f64, height: f64) -> [f64; 3] {
    let e2 = WGS84_F * (2.0 - WGS84_F);
    let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
    let (s, c) = (libm::sin(lat), libm::cos(lat));
    let n = WGS84_A / libm::sqrt(1.0 - e2 * s * s);
    [
        (n + height) * c * libm::cos(lon),
        (n + height) * c * libm::sin(lon),
        (n * (1.0 - e2) + height) * s,
    ]
}
