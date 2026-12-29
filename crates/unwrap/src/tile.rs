use super::simplex::{Edge, solve};
use super::{Grid, cycle_delta};

pub(super) const CORE: usize = 48;
const HALO: usize = 10;
const OVERLAP: usize = 2;

struct Faces(Vec<usize>);

impl Faces {
    fn root(&mut self, mut face: usize) -> usize {
        while self.0[face] != face {
            self.0[face] = self.0[self.0[face]];
            face = self.0[face];
        }
        face
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
    }
}

pub(super) fn flag(
    grid: Grid,
    phase: &[f32],
    coherence: &[f32],
    missing: &[bool],
    doubtful: &mut [bool],
    x: usize,
    y: usize,
) {
    let left = x.saturating_sub(HALO);
    let top = y.saturating_sub(HALO);
    let right = (x + CORE + HALO).min(grid.width);
    let bottom = (y + CORE + HALO).min(grid.height);
    let width = right - left;
    let height = bottom - top;
    if width < 2 || height < 2 {
        return;
    }
    let at = |col, row| grid.index(left + col, top + row);
    let report_left = x.saturating_sub(OVERLAP);
    let report_top = y.saturating_sub(OVERLAP);
    let report_right = (x + CORE + OVERLAP).min(grid.width);
    let report_bottom = (y + CORE + OVERLAP).min(grid.height);

    // Face zero is the exterior. Contract across every missing primal edge,
    // so a whole hole retains its winding even with no valid corners inside.
    let cells = 1 + (width - 1) * (height - 1);
    let cell = |col, row| 1 + row * (width - 1) + col;
    let mut faces = Faces((0..cells).collect());
    let mut boundaries = Vec::new();
    let mut edge = |u, v, positive_face, negative_face| {
        if missing[u] || missing[v] {
            faces.join(positive_face, negative_face);
        } else {
            boundaries.push((u, v, positive_face, negative_face));
        }
    };
    for row in 0..height {
        for col in 0..width {
            let u = at(col, row);
            if col + 1 < width {
                let below = if row + 1 == height { 0 } else { cell(col, row) };
                let above = if row == 0 { 0 } else { cell(col, row - 1) };
                edge(u, at(col + 1, row), below, above);
            }
            if row + 1 < height {
                let left = if col == 0 { 0 } else { cell(col - 1, row) };
                let right = if col + 1 == width { 0 } else { cell(col, row) };
                edge(u, at(col, row + 1), left, right);
            }
        }
    }
    let mut indices = vec![usize::MAX; cells];
    let mut supply = Vec::new();
    for i in 0..cells {
        let root = faces.root(i);
        if indices[root] == usize::MAX {
            indices[root] = supply.len();
            supply.push(0);
        }
        indices[i] = indices[root];
    }

    let dual = || {
        boundaries.iter().filter_map(|&(u, v, p, n)| {
            let (from, to) = (indices[p], indices[n]);
            (from != to).then_some((u, v, from, to))
        })
    };
    for (u, v, from, to) in dual() {
        let delta = cycle_delta(phase[u], phase[v]);
        supply[from] -= delta;
        supply[to] += delta;
    }
    if supply.iter().all(|&b| b == 0) {
        return;
    }
    let (edges, banks): (Vec<_>, Vec<_>) = dual()
        .map(|(u, v, from, to)| {
            let coherence = coherence[u].min(coherence[v]);
            let cost = 1 + (99.0 * f64::from(coherence).powi(2)).round() as i64;
            (Edge { from, to, cost }, (u, v))
        })
        .unzip();

    // A hard tile limit keeps noisy scenes bounded. A tile that runs out of
    // pivots has no certified solution and contributes no published pixels.
    let budget = (2 * edges.len()).min(4000);
    let Some(flow) = solve(&edges, &supply, budget) else {
        for row in report_top..report_bottom {
            let k = grid.index(report_left, row);
            doubtful[k..k + report_right - report_left].fill(true);
        }
        return;
    };
    for (&turns, (u, v)) in flow.iter().zip(banks) {
        if turns == 0 {
            continue;
        }
        for at in [u, v] {
            let (col, row) = (at % grid.width, at / grid.width);
            if (report_left..report_right).contains(&col)
                && (report_top..report_bottom).contains(&row)
            {
                doubtful[at] = true;
            }
        }
    }
}
