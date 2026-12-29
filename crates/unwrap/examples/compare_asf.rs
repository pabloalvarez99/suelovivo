//! Compares with a geocoded ASF HyP3 product unwrapped by SNAPHU.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fs;
use std::path::Path;

use suelovivo_types::Raster;
use suelovivo_unwrap::unwrap;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [dir, width, height] = args.as_slice() else {
        panic!("usage: compare_asf <ENVI directory> <width> <height>");
    };
    let (width, height) = (
        width.parse::<usize>().unwrap(),
        height.parse::<usize>().unwrap(),
    );
    let load = |name| {
        let bytes = fs::read(Path::new(dir).join(name)).unwrap();
        assert_eq!(bytes.len(), 4 * width * height);
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(f32::from_le_bytes)
            .collect::<Vec<_>>()
    };
    let phase = load("wrapped_phase.f32");
    let coherence = load("corr.f32");
    let reference = load("unw_phase.f32");
    let components = load("conncomp.f32");
    let raster = |data| Raster {
        width,
        height,
        data,
    };
    let out = unwrap(&raster(phase), &raster(coherence));

    // Compare one connected region with one reference component, and report
    // overlap with all the reference pixels. The median fixes their gauge.
    let mut sizes = BTreeMap::new();
    let mut total = 0;
    for (&ours, &theirs) in out.component.data.iter().zip(&components) {
        total += usize::from(theirs > 0.0);
        if ours != 0 && theirs > 0.0 {
            *sizes.entry((ours, theirs as u32)).or_insert(0_usize) += 1;
        }
    }
    let ((ours, theirs), count) = sizes.into_iter().max_by_key(|entry| entry.1).unwrap();
    let same = |i: usize| out.component.data[i] == ours && components[i] == theirs as f32;
    let difference = |i: usize| f64::from(out.phase.data[i]) - f64::from(reference[i]);
    let mut deltas: Vec<_> = (0..reference.len())
        .filter(|&i| same(i))
        .map(difference)
        .collect();
    deltas.sort_unstable_by(f64::total_cmp);
    let centre = deltas[count / 2];
    let mut errors = 0;
    let mut fractional = 0.0;
    for delta in deltas {
        let residual = delta - centre;
        let cycles = (residual / TAU).round();
        errors += usize::from(cycles != 0.0);
        fractional += (residual - cycles * TAU).powi(2);
    }
    let (mut edges, mut shifts) = (0, 0);
    for i in (0..reference.len()).filter(|&i| same(i)) {
        let right = (i % width + 1 < width).then_some(i + 1);
        let down = (i + width < reference.len()).then_some(i + width);
        for j in [right, down].into_iter().flatten().filter(|&j| same(j)) {
            edges += 1;
            shifts += usize::from(((difference(j) - difference(i)) / TAU).round() != 0.0);
        }
    }
    println!("common component {count}/{total} reference pixels");
    let n = reference.len();
    let count_if = |f: &dyn Fn(usize) -> bool| (0..n).filter(|&i| f(i)).count();
    let signal = load("corr.f32").iter().filter(|c| **c > 0.0).count();
    let theirs_known = |i: usize| components[i] > 0.0;
    let ours_known = |i: usize| out.component.data[i] != 0;
    println!("raster {n} pixels, {signal} with coherence above zero");
    println!(
        "not compared: {} unknown here, {} in another pair of components",
        count_if(&|i| theirs_known(i) && !ours_known(i)),
        count_if(&|i| theirs_known(i) && ours_known(i) && !same(i)),
    );
    println!(
        "given here and not labeled by SNAPHU: {}",
        count_if(&|i| !theirs_known(i) && ours_known(i))
    );
    println!("integer disagreement {errors}/{count} pixels, {shifts}/{edges} gradients");
    println!(
        "fractional phase disagreement {:.4} rad RMS",
        (fractional / count as f64).sqrt()
    );
}
