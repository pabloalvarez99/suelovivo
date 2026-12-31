//! The invariants of `docs/invariants.md` that concern the encoding and the
//! drawing of the map, over generated values.

use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use suelovivo_bindings::render::{Grid, MIN_COHERENCE, Mode};
use suelovivo_bindings::scene::{Layer, decode, encode};

const SIGNED: [Layer; 3] = [Layer::Phase, Layer::Los, Layer::Velocity];
const UNSIGNED: [Layer; 3] = [Layer::Sigma, Layer::VelocityCi95, Layer::Misfit];

fn config() -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64);
    ProptestConfig {
        cases,
        // The same draws on every run: a red gate is a change in the code.
        rng_seed: RngSeed::Fixed(2015),
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

/// A value, or none, as a layer of one pixel.
fn maybe(range: std::ops::Range<f32>) -> impl Strategy<Value = f32> {
    prop_oneof![1 => Just(f32::NAN), 1 => Just(0.0f32), 6 => range]
}

#[derive(Clone, Debug)]
struct Map {
    coherence: Vec<f32>,
    height: Vec<f32>,
    value: Vec<f32>,
    margin: Vec<f32>,
}

const SIDE: usize = 6;

fn map() -> impl Strategy<Value = Map> {
    let n = SIDE * SIDE;
    (
        prop::collection::vec(maybe(0.0..1.0), n),
        prop::collection::vec(maybe(0.0..4000.0), n),
        prop::collection::vec(maybe(-30.0..30.0), n),
        prop::collection::vec(maybe(0.0..10.0), n),
    )
        .prop_map(|(coherence, height, value, margin)| Map {
            coherence,
            height,
            value,
            margin,
        })
}

fn grid(map: &Map, layer: Layer) -> Grid {
    let mut g = Grid {
        width: SIDE,
        height: SIDE,
        pixel_m: 60.0,
        days: vec![0.0, 90.0, 180.0, 270.0, 360.0],
        ..Grid::default()
    };
    // Every point measured on every date, so that its history holds a rate.
    for k in 0..SIDE * SIDE {
        g.history(k % SIDE, k / SIDE, |_| true);
    }
    g.layers[layer as usize] = encode(layer, &map.value);
    let margin = if layer == Layer::Velocity {
        Layer::VelocityCi95
    } else {
        Layer::Sigma
    };
    g.layers[margin as usize] = encode(margin, &map.margin);
    g.layers[Layer::Coherence as usize] = encode(Layer::Coherence, &map.coherence);
    g.layers[Layer::Height as usize] = encode(Layer::Height, &map.height);
    g
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_value_comes_back_within_half_a_step_with_its_sign(
        v in prop_oneof![1 => Just(0.0f32), 1 => -0.2f32..0.2, 6 => -3000.0f32..3000.0],
    ) {
        for layer in SIGNED.into_iter().chain([Layer::Misfit]) {
            let v = if layer == Layer::Misfit { v.abs() } else { v };
            let back = decode(layer, &encode(layer, &[v]), 0);
            let back = back.expect("a measured number never becomes missing");
            if f64::from(v).abs() <= layer.scale() * 32767.0 {
                prop_assert!((back - f64::from(v)).abs() <= layer.scale() / 2.0 + 1e-9, "{} {} {}", layer.name(), v, back);
            }
            prop_assert!(back * f64::from(v) >= 0.0, "{} turned {} into {}", layer.name(), v, back);
        }
    }

    /// A margin is not a movement: it comes back never narrower and never
    /// zero, and one that is not above zero bounds nothing, so it is missing.
    #[test]
    fn a_margin_comes_back_never_narrower_or_is_missing(
        v in prop_oneof![1 => Just(0.0f32), 1 => -0.2f32..0.2, 6 => -3000.0f32..3000.0],
    ) {
        for layer in [Layer::Sigma, Layer::VelocityCi95] {
            let back = decode(layer, &encode(layer, &[v]), 0);
            if v > 0.0 {
                let back = back.expect("a margin above zero never becomes missing");
                prop_assert!(back > 0.0, "{} turned {} into {}", layer.name(), v, back);
                prop_assert!(back as f32 >= v, "{} narrowed {} to {}", layer.name(), v, back);
                prop_assert!(back - f64::from(v) <= layer.scale() + 1e-9, "{} {} {}", layer.name(), v, back);
            } else {
                prop_assert_eq!(back, None, "{} {}", layer.name(), v);
            }
        }
    }

    /// The same where a rounding could hide: beside each stored value.
    #[test]
    fn a_margin_beside_a_stored_value_comes_back_never_narrower(
        q in prop_oneof![1u16..1000, 1u16..65534], ulps in -3i32..=3,
    ) {
        for layer in [Layer::Sigma, Layer::VelocityCi95] {
            let v = f32::from_bits(((f64::from(q) * layer.scale()) as f32).to_bits().wrapping_add_signed(ulps));
            let back = decode(layer, &encode(layer, &[v]), 0).expect("it fits");
            prop_assert!(back as f32 >= v, "{} narrowed {} to {}", layer.name(), v, back);
        }
    }

    #[test]
    fn missing_stays_missing(which in 0usize..3) {
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for layer in [SIGNED[which], UNSIGNED[which], Layer::Coherence, Layer::Height, Layer::Used] {
                prop_assert_eq!(decode(layer, &encode(layer, &[v]), 0), None);
            }
        }
    }

    /// Unknown ground is grey; outside the radar nothing is painted.
    #[test]
    fn no_data_is_never_drawn_as_still(map in map(), series in any::<bool>()) {
        let layer = if series { Layer::Velocity } else { Layer::Los };
        let g = grid(&map, layer);
        let modes: &[Mode] = if series { &[Mode::Millimetres] } else { &[Mode::Millimetres, Mode::Rings] };
        for &mode in modes {
            let rgba = if mode == Mode::Rings { grid(&map, Layer::Phase).render(mode) } else { g.render(mode) };
            for (i, px) in rgba.chunks(4).enumerate() {
                let coherent = map.coherence[i].is_finite()
                    && g.value(Layer::Coherence, i % SIDE, i / SIDE).unwrap() >= MIN_COHERENCE;
                // Rings draw the phase, the others a value; both need a margin.
                let known = coherent && map.value[i].is_finite() && map.margin[i] > 0.0;
                prop_assert_eq!(px[3] == 255, map.height[i].is_finite(), "footprint of pixel {}", i);
                let grey = px[0] == px[1] && px[1] == px[2];
                prop_assert!(known || px[3] == 0 || grey, "pixel {} drawn {:?}", i, px);
            }
        }
    }

    /// Over level ground, still ground has none of the shades of unknown ground.
    #[test]
    fn still_ground_is_not_drawn_as_unknown(height in 0.0f32..4000.0, v in -0.05f32..0.05) {
        let level = |coherence: f32| Map {
            coherence: vec![coherence; SIDE * SIDE],
            height: vec![height; SIDE * SIDE],
            value: vec![v; SIDE * SIDE],
            margin: vec![1.0; SIDE * SIDE],
        };
        let draw = |m: &Map| grid(m, Layer::Velocity).render(Mode::Millimetres);
        let still = draw(&level(0.9));
        let unknown = draw(&level(0.1));
        for px in still.chunks(4) {
            prop_assert!(unknown.chunks(4).all(|u| u != px), "{:?}", px);
        }
    }

    #[test]
    fn colour_says_the_direction(v in 2.0f32..3000.0) {
        for sign in [1.0f32, -1.0] {
            let map = Map {
                coherence: vec![0.9; SIDE * SIDE],
                height: vec![500.0; SIDE * SIDE],
                value: vec![sign * v; SIDE * SIDE],
                margin: vec![0.1; SIDE * SIDE],
            };
            let px = grid(&map, Layer::Velocity).render(Mode::Millimetres);
            prop_assert_eq!(px[0] > px[2], sign > 0.0, "{} drawn {:?}", sign * v, &px[..4]);
        }
    }

    /// Within its margin a movement gets neither colour of a direction.
    #[test]
    fn nothing_within_its_margin_is_coloured(v in -30.0f32..30.0, over in 0.0f32..10.0) {
        let map = Map {
            coherence: vec![0.9; SIDE * SIDE],
            height: vec![500.0; SIDE * SIDE],
            value: vec![v; SIDE * SIDE],
            margin: vec![v.abs() + over; SIDE * SIDE],
        };
        let px = grid(&map, Layer::Velocity).render(Mode::Millimetres);
        prop_assert!(px[0] == px[1] && px[1] == px[2], "{} drawn {:?}", v, &px[..4]);
    }

    /// Hatching: over unknown ground two shades of grey appear.
    #[test]
    fn unknown_ground_is_hatched(height in 0.0f32..4000.0) {
        let map = Map {
            coherence: vec![0.1; SIDE * SIDE],
            height: vec![height; SIDE * SIDE],
            value: vec![0.0; SIDE * SIDE],
            margin: vec![1.0; SIDE * SIDE],
        };
        let mut shades: Vec<u8> = grid(&map, Layer::Velocity).render(Mode::Millimetres).chunks(4).map(|p| p[0]).collect();
        shades.sort_unstable();
        shades.dedup();
        prop_assert!(shades.len() >= 2, "{:?}", shades);
    }
}
