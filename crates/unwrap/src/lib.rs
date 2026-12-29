//! Coherence-weighted phase unwrapping on a four-connected radar grid.

mod simplex;
mod tile;

use std::f64::consts::{PI, TAU};
use suelovivo_types::Raster;

const MIN_COHERENCE: f32 = 0.50;
const MIN_HALF_CYCLE_MARGIN: f64 = 0.15;
const UNVISITED: i32 = i32::MIN;
const UNRESOLVED: i32 = i32::MAX;

/// Phase and component labels on the input grid.
pub struct Unwrapped {
    /// Radians. NaN where the mask or consistency checks remove a pixel.
    pub phase: Raster<f32>,
    /// Zero means missing. Each positive label has its own unknown integer
    /// cycle offset. Reference each label independently before computing LOS.
    pub component: Raster<u32>,
}

#[derive(Clone, Copy)]
struct Grid {
    width: usize,
    height: usize,
}

impl Grid {
    fn index(self, x: usize, y: usize) -> usize {
        y * self.width + x
    }

    fn neighbours(self, k: usize) -> [Option<usize>; 4] {
        let (x, y) = (k % self.width, k / self.width);
        [
            (x > 0).then(|| k - 1),
            (x + 1 < self.width).then(|| k + 1),
            (y > 0).then(|| k - self.width),
            (y + 1 < self.height).then(|| k + self.width),
        ]
    }

    fn core(self, k: usize) -> (usize, usize) {
        ((k % self.width) / tile::CORE, (k / self.width) / tile::CORE)
    }
}

fn cycle_delta(from: f32, to: f32) -> i32 {
    let raw = f64::from(to) - f64::from(from);
    i32::from(raw < -PI) - i32::from(raw > PI)
}

/// Unwraps phase on the radar grid. Non-finite phase, coherence below 0.50
/// or outside [0, 1], singletons, and unresolved regions yield NaN with label zero.
/// Gradients close to half a cycle, abrupt changes of slope, and the banks
/// of minimum-cost-flow cuts are masked. Where paths disagree across tiles,
/// only independently closed regions within tile cores receive labels.
/// Each label uses its first pixel in row order as the gauge.
/// A single wrapped pair cannot identify phase that was already aliased when
/// sampled, even with perfect coherence.
///
/// # Panics
///
/// Panics if the raster shapes differ, storage does not match a shape, the
/// rasters have more than i32::MAX pixels, or a finite phase is outside ±π.
pub fn unwrap(phase: &Raster<f32>, coherence: &Raster<f32>) -> Unwrapped {
    let grid = Grid {
        width: phase.width,
        height: phase.height,
    };
    let n = grid.width.checked_mul(grid.height).unwrap();
    assert_eq!(
        (grid.width, grid.height),
        (coherence.width, coherence.height)
    );
    assert_eq!(phase.data.len(), n);
    assert_eq!(coherence.data.len(), n);
    assert!(i32::try_from(n).is_ok(), "too many pixels");
    let phase_bound = std::f32::consts::PI;
    let valid: Vec<_> = phase
        .data
        .iter()
        .zip(&coherence.data)
        .map(|(&p, &c)| {
            assert!(!p.is_finite() || p.abs() <= phase_bound, "phase outside ±π");
            p.is_finite() && (MIN_COHERENCE..=1.0).contains(&c)
        })
        .collect();
    let mut missing: Vec<_> = valid.iter().map(|&ok| !ok).collect();
    for k in 0..n {
        if !valid[k] {
            continue;
        }
        let [left, right, up, down] = grid.neighbours(k);
        for next in [right, down].into_iter().flatten() {
            if valid[next] {
                let raw = f64::from(phase.data[next]) - f64::from(phase.data[k]);
                let quality = f64::from(coherence.data[k].min(coherence.data[next]));
                let margin = MIN_HALF_CYCLE_MARGIN + 1.3 * (1.0 - quality);
                if (raw.abs() - PI).abs() <= margin {
                    missing[k] = true;
                    missing[next] = true;
                }
            }
        }
        let gradient = |next: usize| {
            let (a, b) = (phase.data[k], phase.data[next]);
            f64::from(b) - f64::from(a) + f64::from(cycle_delta(a, b)) * TAU
        };
        for opposite in [left.zip(right), up.zip(down)].into_iter().flatten() {
            let (a, b) = opposite;
            if valid[a] && valid[b] && (gradient(a) + gradient(b)).abs() > PI {
                missing[k] = true;
            }
        }
    }

    let mut doubtful = missing.clone();
    if n > 0 {
        for y in (0..grid.height).step_by(tile::CORE) {
            for x in (0..grid.width).step_by(tile::CORE) {
                tile::flag(
                    grid,
                    &phase.data,
                    &coherence.data,
                    &missing,
                    &mut doubtful,
                    x,
                    y,
                );
            }
        }
    }
    let (values, labels) = integrate(grid, &phase.data, &doubtful);
    Unwrapped {
        phase: Raster {
            width: grid.width,
            height: grid.height,
            data: values,
        },
        component: Raster {
            width: grid.width,
            height: grid.height,
            data: labels,
        },
    }
}

fn integrate(grid: Grid, phase: &[f32], doubtful: &[bool]) -> (Vec<f32>, Vec<u32>) {
    let n = phase.len();
    let mut value = vec![f32::NAN; n];
    let mut label = vec![0; n];
    let mut cycles = vec![UNVISITED; n];
    let mut queue = Vec::new();
    let mut component = 0;
    let mut retry = false;
    for pending in [UNVISITED, UNRESOLVED] {
        if pending == UNRESOLVED && !retry {
            break;
        }
        for k in 0..n {
            if doubtful[k] || cycles[k] != pending {
                continue;
            }
            let closed = trace(grid, phase, doubtful, k, pending, &mut cycles, &mut queue);
            if closed && queue.len() > 1 {
                component += 1;
                for &i in &queue {
                    let i = i as usize;
                    value[i] = (f64::from(phase[i]) + f64::from(cycles[i]) * TAU) as f32;
                    label[i] = component;
                }
            } else if !closed && pending == UNVISITED {
                retry = true;
                for &i in &queue {
                    cycles[i as usize] = UNRESOLVED;
                }
            }
        }
    }
    (value, label)
}

fn trace(
    grid: Grid,
    phase: &[f32],
    doubtful: &[bool],
    start: usize,
    pending: i32,
    cycles: &mut [i32],
    queue: &mut Vec<u32>,
) -> bool {
    let isolate = (pending == UNRESOLVED).then(|| grid.core(start));
    cycles[start] = 0;
    queue.clear();
    queue.push(start as u32);
    let mut head = 0;
    let mut closed = true;
    while head < queue.len() {
        let i = queue[head] as usize;
        head += 1;
        for j in grid.neighbours(i).into_iter().flatten() {
            if doubtful[j] || isolate.is_some_and(|core| grid.core(j) != core) {
                continue;
            }
            let next = cycles[i] + cycle_delta(phase[i], phase[j]);
            if cycles[j] == pending {
                cycles[j] = next;
                queue.push(j as u32);
            } else if cycles[j] != next {
                closed = false;
            }
        }
    }
    closed
}
