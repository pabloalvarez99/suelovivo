//! A real Sentinel-1B annotation (Alps, 2021-04-01), checked against ESA's own
//! geolocation grid: an answer computed by their processor, not by this code.
//! Contains modified Copernicus Sentinel data 2021; see `DATA.md`.

use suelovivo_sar::{annotation::Annotation, geodesy, orbit};
use suelovivo_types::SPEED_OF_LIGHT;

fn annotation() -> Annotation {
    Annotation::parse(include_str!("data/s1b-iw1-vv-20210401.xml")).unwrap()
}

#[test]
fn reads_the_burst_parameters() {
    let a = annotation();
    assert_eq!((a.swath.as_str(), a.polarisation.as_str()), ("IW1", "VV"));
    assert_eq!((a.lines_per_burst, a.samples_per_burst), (1501, 21632));
    assert_eq!(a.bursts[0].first_valid.len(), 1501);
    let (geometry, tops) = a.burst(1).unwrap();
    assert!((geometry.wavelength - 0.055_466).abs() < 1e-6);
    assert!((geometry.range_spacing - 2.329_562).abs() < 1e-6);
    assert!((tops.steering_rate.to_degrees() - 1.590_368_784).abs() < 1e-9);
    assert!(
        (-2400.0..-1700.0).contains(&tops.fm_rate.at(geometry.near_range * 2.0 / SPEED_OF_LIGHT))
    );
    // Middle of a 1501-line burst, and the centre column of 21632.
    assert!(
        (tops.mid_time - geometry.first_line_time - 750.0 * geometry.line_interval).abs() < 1e-7
    );
    let centre = (geometry.near_range + 10_815.5 * geometry.range_spacing) * 2.0 / SPEED_OF_LIGHT;
    assert!((tops.mid_range_time - centre).abs() < 1e-12);
    assert!(a.burst(2).is_err());
}

/// Slant range and zero-Doppler time of every grid point must come out of the
/// orbit interpolation and the WGS84 conversion.
#[test]
fn orbit_and_geodesy_agree_with_esa_geolocation() {
    let a = annotation();
    assert!(a.grid.len() > 100);
    let (mut worst_range, mut worst_along) = (0.0f64, 0.0f64);
    for p in &a.grid {
        let state = orbit::interpolate(&a.orbit, p.azimuth_time).unwrap();
        let ground = geodesy::to_ecef(p.latitude, p.longitude, p.height);
        let look: [f64; 3] = std::array::from_fn(|i| ground[i] - state.position[i]);
        let dot = |u: &[f64; 3], v: &[f64; 3]| u.iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
        let range = dot(&look, &look).sqrt();
        worst_range = worst_range.max((range - p.range_time * SPEED_OF_LIGHT / 2.0).abs());
        // How far along track the point is from the zero-Doppler plane, m.
        worst_along = worst_along.max(
            (dot(&look, &state.velocity) / dot(&state.velocity, &state.velocity).sqrt()).abs(),
        );
    }
    println!("worst slant range error {worst_range:.4} m, along track {worst_along:.4} m");
    assert!(worst_range < 0.5, "{worst_range}");
    assert!(worst_along < 2.0, "{worst_along}");
}
