use terreno_tiles::{Error, decode, encode};

/// Hills and a valley with holes, from a fixed formula.
fn surface(width: usize, height: usize) -> Vec<f32> {
    (0..width * height)
        .map(|i| {
            let (x, y) = ((i % width) as f32, (i / width) as f32);
            if i % 97 == 13 {
                f32::NAN
            } else {
                120.0 + 0.8 * x + 40.0 * (y * 0.07).sin() + ((x * y) % 7.0)
            }
        })
        .collect()
}

#[test]
fn error_is_at_most_half_a_step_and_holes_survive() {
    let values = surface(160, 120);
    for step in [0.1, 1.0, 5.0] {
        let tile = decode(&encode(&values, 160, step).unwrap()).unwrap();
        assert_eq!((tile.width, tile.height), (160, 120));
        for (a, b) in values.iter().zip(&tile.values) {
            assert_eq!(a.is_nan(), b.is_nan());
            assert!(
                a.is_nan() || (a - b).abs() <= step * 0.5 + 1e-4,
                "{a} {b} {step}"
            );
        }
    }
}

#[test]
fn smooth_ground_compresses_well() {
    let ramp: Vec<f32> = (0..256 * 256).map(|i| (i % 256 + i / 256) as f32).collect();
    assert!(encode(&ramp, 256, 1.0).unwrap().len() < 1000);
}

#[test]
fn damaged_tiles_are_rejected_not_misread() {
    let good = encode(&surface(40, 30), 40, 1.0).unwrap();
    for keep in 0..good.len() {
        assert!(decode(&good[..keep]).is_err());
    }
    for i in 0..good.len() {
        let mut bad = good.clone();
        bad[i] ^= 0x55;
        let _ = decode(&bad);
    }
    assert!(matches!(
        encode(&[1.0], 1, 0.0),
        Err(Error::BadInput("step"))
    ));
    assert!(encode(&[1.0, 2.0, 3.0], 2, 1.0).is_err());
}
