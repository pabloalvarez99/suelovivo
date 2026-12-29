use std::f64::consts::{PI, TAU};

use suelovivo_types::Raster;
use suelovivo_unwrap::unwrap;

fn raster(width: usize, height: usize, f: impl Fn(usize, usize) -> f32) -> Raster<f32> {
    Raster {
        width,
        height,
        data: (0..width * height)
            .map(|i| f(i % width, i / width))
            .collect(),
    }
}

fn wrapped(phase: f64) -> f32 {
    ((phase + PI).rem_euclid(TAU) - PI) as f32
}

#[test]
fn recovers_several_fringes_through_tile_seams_and_around_a_hole() {
    let (width, height) = (150, 127);
    let truth = |x: usize, y: usize| 0.91 * x as f64 - 0.62 * y as f64 + 2.0;
    let hole = |x, y| (29..106).contains(&x) && (27..91).contains(&y);
    let phase = raster(width, height, |x, y| {
        if hole(x, y) {
            f32::NAN
        } else {
            wrapped(truth(x, y))
        }
    });
    let coherence = raster(width, height, |_, _| 0.95);
    let out = unwrap(&phase, &coherence);
    for (i, (&value, &component)) in out.phase.data.iter().zip(&out.component.data).enumerate() {
        let (x, y) = (i % width, i / width);
        if hole(x, y) {
            assert!(value.is_nan());
            assert_eq!(component, 0);
        } else {
            assert_eq!(component, 1, "{x},{y}");
            assert!((f64::from(value) - truth(x, y)).abs() < 1e-5, "{x},{y}");
        }
    }
}

#[test]
fn no_zero_motion_is_invented_between_disconnected_islands() {
    let phase = raster(9, 1, |x, _| wrapped(1.1 * x as f64 + 2.0));
    let coherence = raster(9, 1, |x, _| match x {
        3 => 0.0,
        4 => f32::NAN,
        5 => 1.1,
        _ => 1.0,
    });
    let out = unwrap(&phase, &coherence);
    assert_eq!(out.component.data, [1, 1, 1, 0, 0, 0, 2, 2, 2]);
    assert!(out.phase.data[3..6].iter().all(|p| p.is_nan()));
    assert!((out.phase.data[2] - out.phase.data[0] - 2.2).abs() < 1e-6);
    assert!((out.phase.data[8] - out.phase.data[6] - 2.2).abs() < 1e-6);
}

#[test]
fn a_half_cycle_edge_is_ambiguous_even_at_full_coherence() {
    let phase = raster(8, 1, |x, _| if x < 4 { 0.0 } else { std::f32::consts::PI });
    let coherence = raster(8, 1, |_, _| 1.0);
    let out = unwrap(&phase, &coherence);
    assert_eq!(out.component.data, [1, 1, 1, 0, 0, 2, 2, 2]);
    assert!(out.phase.data[3..5].iter().all(|p| p.is_nan()));
}

#[test]
fn a_weak_corridor_cannot_transfer_the_reference_between_two_banks() {
    let phase = raster(90, 60, |x, y| wrapped(0.11 * x as f64 - 0.08 * y as f64));
    let coherence = raster(
        90,
        60,
        |x, _| {
            if (42..50).contains(&x) { 0.46 } else { 0.91 }
        },
    );
    let out = unwrap(&phase, &coherence);
    for row in out.component.data.as_chunks::<90>().0 {
        assert_eq!(&row[0..42], &[1; 42]);
        assert_eq!(&row[42..50], &[0; 8]);
        assert_eq!(&row[50..90], &[2; 40]);
    }
}

#[test]
fn a_residue_free_spike_with_aliased_gradients_is_unknown() {
    let phase = raster(15, 7, |x, _| {
        wrapped(0.52 * x as f64 + if x == 7 { 4.3 } else { 0.0 })
    });
    let coherence = raster(15, 7, |_, _| 0.9);
    let out = unwrap(&phase, &coherence);
    for (phase, label) in out
        .phase
        .data
        .as_chunks::<15>()
        .0
        .iter()
        .zip(out.component.data.as_chunks::<15>().0)
    {
        assert!(phase[7].is_nan());
        assert_eq!(label[7], 0);
        assert_eq!(&label[..7], &[1; 7]);
        assert_eq!(&label[8..], &[2; 7]);
    }
}

#[test]
fn an_isolated_sample_has_no_relative_phase() {
    let phase = raster(1, 1, |_, _| 0.15);
    let coherence = raster(1, 1, |_, _| 0.95);
    let out = unwrap(&phase, &coherence);
    assert!(out.phase.data[0].is_nan());
    assert_eq!(out.component.data, [0]);
}

#[test]
fn a_winding_around_a_masked_hole_cannot_be_reported_as_one_resolved_loop() {
    let (width, height) = (29, 29);
    let hole = |x, y| (12..17).contains(&x) && (12..17).contains(&y);
    let phase = raster(width, height, |x, y| {
        if hole(x, y) {
            f32::NAN
        } else {
            (y as f64 - 14.17).atan2(x as f64 - 14.37) as f32
        }
    });
    let coherence = raster(
        width,
        height,
        |x, y| {
            if y == 14 && x < 12 { 0.55 } else { 0.95 }
        },
    );
    let out = unwrap(&phase, &coherence);
    assert!(out.phase.data[14 * width].is_nan(), "cut bank");
    assert_ne!(out.component.data[0], 0);
    assert_eq!(out.component.data[0], out.component.data[width - 1]);
    assert!(out.component.data.iter().filter(|&&c| c != 0).count() > 750);
    for (&input, &output) in phase.data.iter().zip(&out.phase.data) {
        if output.is_finite() {
            let cycles = f64::from(output - input) / TAU;
            assert!((cycles - cycles.round()).abs() < 2e-7);
        }
    }
}

#[test]
fn an_unresolved_winding_across_seams_leaves_independent_local_references() {
    let (width, height) = (145, 121);
    let phase = raster(width, height, |x, y| {
        if (61..68).contains(&x) && (61..68).contains(&y) {
            f32::NAN
        } else {
            (y as f64 - 64.17).atan2(x as f64 - 64.37) as f32
        }
    });
    let coherence = raster(width, height, |_, _| 0.95);
    let out = unwrap(&phase, &coherence);
    let labels = &out.component.data;
    assert_ne!(labels[0], 0, "the northwest core is internally consistent");
    assert_ne!(
        labels[144], 0,
        "the northeast core is internally consistent"
    );
    assert_ne!(labels[0], labels[144], "the two gauges are independent");
    let known = labels.iter().filter(|&&c| c != 0).count();
    assert!(known > 16_000, "{known} values resolved");
}
