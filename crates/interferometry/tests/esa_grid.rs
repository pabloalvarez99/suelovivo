//! Both directions of the range-Doppler geometry against the geolocation grid of
//! a real Sentinel-1B annotation (Alps, 2021-04-01), which ESA's processor
//! computed. Contains modified Copernicus Sentinel data 2021; see `DATA.md`.

use suelovivo_interferometry::geo::{self, Geodetic};
use suelovivo_sar::annotation::Annotation;
use suelovivo_types::SPEED_OF_LIGHT;

#[test]
fn matches_esa_geolocation() {
    let a =
        Annotation::parse(include_str!("../../sar/tests/data/s1b-iw1-vv-20210401.xml")).unwrap();
    assert!(a.grid.len() > 100);
    // Worst range (m), along-track (s) and ground position (m) differences.
    let (mut range_error, mut time_error, mut ground_error) = (0.0f64, 0.0f64, 0.0f64);
    for p in &a.grid {
        let range = p.range_time * SPEED_OF_LIGHT / 2.0;
        let esa = Geodetic {
            lat: p.latitude,
            lon: p.longitude,
            height: p.height,
        };
        let (t, r) = geo::geo_to_radar(&a.orbit, geo::to_ecef(esa), p.azimuth_time).unwrap();
        range_error = range_error.max((r - range).abs());
        time_error = time_error.max((t - p.azimuth_time).abs());
        let ours =
            geo::radar_to_geo(&a.orbit, p.azimuth_time, range, |_, _| Some(p.height)).unwrap();
        let (x, y) = (geo::to_ecef(ours), geo::to_ecef(esa));
        ground_error = ground_error.max(geo::norm(std::array::from_fn(|i| x[i] - y[i])));
    }
    println!("range {range_error:.4} m, time {time_error:.2e} s, ground {ground_error:.3} m");
    assert!(range_error < 0.01, "{range_error}");
    assert!(time_error < 5e-5, "{time_error}");
    assert!(ground_error < 0.5, "{ground_error}");
}
