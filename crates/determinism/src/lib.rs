//! One hash over everything the engines compute for a fixed input, so that
//! `scripts/determinism.sh` can compare native runs with different thread
//! counts against WebAssembly, bit by bit.

use suelovivo_interferometry::{
    GeometryMap, Look, amplitude_shift, geocode, goldstein, interferogram, resample_secondary,
    spectral_diversity,
};
use suelovivo_synth::Scene;
use suelovivo_timeseries::{Network, Pair, invert_stack};
use suelovivo_types::Raster;

/// FNV-1a.
struct Hash(u64);

impl Hash {
    fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }
    fn floats(&mut self, values: &[f32]) {
        for v in values {
            // The sign and payload of a NaN are up to the hardware.
            let v = if v.is_nan() { f32::NAN } else { *v };
            self.bytes(&v.to_bits().to_le_bytes());
        }
    }
    fn doubles(&mut self, values: &[f64]) {
        for v in values {
            let v = if v.is_nan() { f64::NAN } else { *v };
            self.bytes(&v.to_bits().to_le_bytes());
        }
    }
}

/// Runs a two-burst synthetic pair and a small series through the engines.
pub fn digest() -> u64 {
    let scene = Scene {
        lines: 128,
        samples: 384,
        bursts: 2,
        overlap: 48,
        timing_error: 0.01,
        ..Scene::default()
    };
    let pair = scene.generate();
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);

    let chain: Vec<_> = (0..2)
        .map(|b| {
            let (reference, secondary) = (&pair.reference[b], &pair.secondary[b]);
            let map = GeometryMap::new(reference, secondary, &pair.dem, 4, 8);
            let resampled = resample_secondary(reference, secondary, &map, (0.0, 0.0));
            (map, resampled)
        })
        .collect();
    if let Some((lines, samples)) = amplitude_shift(&pair.reference[0], &chain[0].1) {
        hash.doubles(&[lines, samples]);
    }
    let look = |b: usize, first_line| Look {
        reference: &pair.reference[b],
        secondary: &chain[b].1,
        first_line,
    };
    let early = look(0, scene.lines - scene.overlap);
    if let Some(found) = spectral_diversity(&early, &look(1, 0), scene.overlap) {
        hash.doubles(&[found.lines, found.agreement]);
    }
    let out = interferogram(&pair.reference[0], &chain[0].1, &chain[0].0, (2, 8));
    hash.floats(&out.phase.data);
    hash.floats(&out.coherence.data);
    hash.doubles(&out.latitude.data);
    hash.doubles(&out.longitude.data);
    hash.floats(&goldstein(&out.phase, 0.6).data);
    if let Some(grid) = geocode(&out, 30.0) {
        hash.doubles(&grid.bounds);
        hash.floats(&grid.phase.data);
        hash.floats(&grid.coherence.data);
    }

    // This masked vortex forces a nonzero flow from the hole to the boundary.
    let side = 70;
    let wrapped = Raster {
        width: side,
        height: side,
        data: (0..side * side)
            .map(|k| {
                let x = (k % side) as f32 - 30.3;
                let y = (k / side) as f32 - 33.2;
                if x.abs() < 2.5 && y.abs() < 2.5 {
                    f32::NAN
                } else {
                    libm::atan2f(y, x)
                }
            })
            .collect(),
    };
    let coherence = Raster {
        width: side,
        height: side,
        data: (0..side * side)
            .map(|k| if k / side == 33 { 0.55 } else { 0.9 })
            .collect(),
    };
    let unwrapped = suelovivo_unwrap::unwrap(&wrapped, &coherence);
    hash.floats(&unwrapped.phase.data);
    for label in unwrapped.component.data {
        hash.bytes(&label.to_le_bytes());
    }

    // A series made from the phase itself, scaled to millimetres.
    let network = Network {
        days: vec![0.0, 90.0, 180.0, 270.0, 360.0],
        pairs: [(0, 1), (1, 2), (2, 3), (3, 4), (0, 2), (1, 3), (2, 4)]
            .map(|(first, second)| Pair { first, second })
            .to_vec(),
    };
    let stack: Vec<Raster<f32>> = network
        .pairs
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let mut r = out.phase.clone();
            let span = (p.second - p.first) as f32;
            r.data
                .iter_mut()
                .for_each(|v| *v *= 0.004 * span + 0.0001 * k as f32);
            r
        })
        .collect();
    let coherence = vec![out.coherence.clone(); stack.len()];
    let series = invert_stack(&network, &stack, &coherence);
    for layer in &series.displacement {
        hash.floats(&layer.data);
    }
    hash.floats(&series.velocity.data);
    hash.floats(&series.velocity_sigma.data);
    hash.floats(&series.velocity_ci95.data);
    hash.0
}

/// The same value for a WebAssembly host.
#[cfg(target_arch = "wasm32")]
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn suelovivo_digest() -> u64 {
    digest()
}
