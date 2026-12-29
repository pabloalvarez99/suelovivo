//! Loads the real relief around Copiapó and checks that a scene can use it.
//!
//! `cargo run --release -p suelovivo-synth --example copiapo -- CACHE_DIR`

use suelovivo_sar::dem::{self, Area};
use suelovivo_synth::{Scene, copiapo};

fn main() {
    let cache = std::env::args_os()
        .nth(1)
        .expect("usage: copiapo CACHE_DIR");
    let mut scene = Scene {
        latitude: copiapo::CENTRE.0,
        longitude: copiapo::CENTRE.1,
        heading: copiapo::DESCENDING_HEADING,
        incidence: copiapo::INCIDENCE,
        hills: Vec::new(),
        ..Scene::default()
    };
    let (north, west, south, east) = scene.footprint(600.0);
    let area = Area {
        north,
        west,
        south,
        east,
    };
    let terrain = dem::load(area, 1.0 / 3600.0, cache.as_ref()).expect("relief");
    scene.terrain = Some(terrain);
    let pair = scene.generate();
    let heights = &pair.truth[0].height.data;
    let low = heights.iter().fold(f32::MAX, |a, &b| a.min(b));
    let high = heights.iter().fold(f32::MIN, |a, &b| a.max(b));
    println!("footprint {north:.3} {west:.3} {south:.3} {east:.3}");
    println!("ellipsoidal height seen by the image: {low:.0} to {high:.0} m");
    println!(
        "passes 2023-2025: {} descending, {} ascending",
        copiapo::DESCENDING_DAYS.len(),
        copiapo::ASCENDING_DAYS.len()
    );
}
