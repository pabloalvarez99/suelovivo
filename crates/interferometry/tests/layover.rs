//! Ground that answers from two places at once gets no position.

use suelovivo_interferometry::GeometryMap;
use suelovivo_interferometry::geo::{geo_to_radar, layover, pixel_to_radar, radar_to_geo, to_ecef};
use suelovivo_synth::Scene;
use suelovivo_types::Dem;

/// A cone of the given slope and height in the middle of the scene's terrain,
/// which is otherwise flat.
fn cone(flat: &Dem, scene: &Scene, slope: f64, height: f64) -> Dem {
    let mut dem = flat.clone();
    let width = dem.height.width;
    for (k, h) in dem.height.data.iter_mut().enumerate() {
        let lat = dem.north - (k / width) as f64 * dem.lat_step;
        let lon = dem.west + (k % width) as f64 * dem.lon_step;
        let east = (lon - scene.longitude) * 111_320.0 * scene.latitude.to_radians().cos();
        let north = (lat - scene.latitude) * 111_132.0;
        let out = east.hypot(north);
        *h = (scene.base_height + (height - out * slope.to_radians().tan()).max(0.0)) as f32;
    }
    dem
}

#[test]
fn a_slope_steeper_than_the_incidence_folds_and_is_left_out() {
    let scene = Scene {
        hills: vec![],
        lines: 128,
        samples: 512,
        deformation: vec![],
        ..Scene::default()
    };
    let pair = scene.generate();
    let reference = &pair.reference[0];
    let g = &reference.geometry;
    let line = 64.0;
    let (t, near) = pixel_to_radar(g, line, 0.0);
    let (_, far) = pixel_to_radar(g, line, 511.0);
    let walk = |dem: &Dem| layover(&g.orbit, t, near, far, dem, 10.0).unwrap();
    assert!(walk(&pair.dem).is_empty());
    assert!(walk(&cone(&pair.dem, &scene, 25.0, 250.0)).is_empty());

    let steep = cone(&pair.dem, &scene, 55.0, 400.0);
    let folded = walk(&steep);
    assert_eq!(folded.len(), 1, "{folded:?}");
    let (low, high) = folded[0];
    assert!(high - low > 50.0, "{folded:?}");

    // Checked the other way round, from the ground to the radar: along the
    // line of this pixel row, a range in the fold is met three times.
    let flat = |r: f64| radar_to_geo(&g.orbit, t, r, |_, _| Some(scene.base_height)).unwrap();
    let (a, b) = (flat(near), flat(far));
    let meets = |range: f64| {
        let ranges: Vec<f64> = (-2000..4000)
            .filter_map(|k| {
                let u = f64::from(k) / 2000.0;
                let (lat, lon) = (a.lat + u * (b.lat - a.lat), a.lon + u * (b.lon - a.lon));
                let height = suelovivo_interferometry::geo::dem_height(&steep, lat, lon)?;
                let ground = suelovivo_interferometry::geo::Geodetic { lat, lon, height };
                Some(geo_to_radar(&g.orbit, to_ecef(ground), t)?.1)
            })
            .collect();
        ranges
            .windows(2)
            .filter(|w| (w[0] - range) * (w[1] - range) < 0.0)
            .count()
    };
    assert_eq!(meets((low + high) / 2.0), 3);
    assert_eq!(meets(low - 20.0), 1);
    assert_eq!(meets(high + 20.0), 1);

    let map = GeometryMap::new(reference, &pair.secondary[0], &steep, 4, 8);
    let (mut out, mut kept) = (0, 0);
    for i in 0..64 {
        let sample = f64::from(i * 8);
        let range = pixel_to_radar(g, line, sample).1;
        let placed = map.at(line, sample).lat.is_finite();
        if low <= range && range <= high {
            assert!(!placed, "sample {sample} sits in the fold");
            out += 1;
        } else {
            kept += usize::from(placed);
        }
    }
    assert!(out > 0 && kept > 32, "{out} left out, {kept} placed");
}
