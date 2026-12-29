//! A relief given from outside, and the real passes over Copiapó.

use suelovivo_synth::{Scene, copiapo};
use suelovivo_types::{Dem, Raster};

fn scene() -> Scene {
    Scene {
        lines: 64,
        samples: 128,
        hills: Vec::new(),
        ..Scene::default()
    }
}

/// A slope that rises 3000 m per degree of longitude, on the footprint.
fn slope(scene: &Scene, shrink: f64) -> Dem {
    let (north, west, south, east) = scene.footprint(300.0);
    let (north, south) = (north - shrink, south + shrink);
    let (west, east) = (west + shrink, east - shrink);
    let step = 1.0 / 3600.0;
    let width = ((east - west) / step).ceil() as usize + 1;
    let height = ((north - south) / step).ceil() as usize + 1;
    let mut raster = Raster::<f32>::new(width, height);
    for (k, v) in raster.data.iter_mut().enumerate() {
        let lon = west + (k % width) as f64 * step;
        *v = (400.0 + 3000.0 * (lon - scene.longitude)) as f32;
    }
    Dem {
        north,
        west,
        lat_step: step,
        lon_step: step,
        height: raster,
    }
}

#[test]
fn the_pixels_see_the_relief_that_was_given() {
    let mut s = scene();
    s.terrain = Some(slope(&s, 0.0));
    let pair = s.generate();
    let truth = &pair.truth[0];
    let mut worst = 0.0f64;
    for (&lon, &h) in truth.longitude.data.iter().zip(&truth.height.data) {
        let expected = 400.0 + 3000.0 * (lon - s.longitude);
        worst = worst.max((f64::from(h) - expected).abs());
    }
    assert!(worst < 0.1, "{worst} m away from the slope");
    let (low, high) = truth
        .height
        .data
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
    assert!(
        high - low > 15.0,
        "the slope is not in view: {low} to {high}"
    );
}

#[test]
#[should_panic(expected = "does not cover")]
fn a_relief_that_is_too_small_is_refused() {
    let mut s = scene();
    s.terrain = Some(slope(&s, 0.02));
    let _ = s.generate();
}

#[test]
fn the_copiapo_passes_are_in_order_and_span_three_years() {
    for days in [&copiapo::DESCENDING_DAYS[..], &copiapo::ASCENDING_DAYS[..]] {
        assert!(days.windows(2).all(|w| w[0] < w[1]));
        assert!(*days.last().unwrap() < 3 * 365 + 1);
    }
}
