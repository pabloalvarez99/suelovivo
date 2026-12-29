//! Cholesky for the normal equations of one pixel. Interferograms tie dates that
//! are close, so most of the matrix is zero far from the diagonal; skipping that
//! part (which stays zero in the factor) gives the same numbers sooner.

/// Solves `a x = b` for a symmetric positive-definite row-major `a`.
pub fn solve_positive(mut a: Vec<f64>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    // First column of each row that is not zero.
    let first: Vec<usize> = (0..n)
        .map(|i| (0..i).find(|&j| a[i * n + j] != 0.0).unwrap_or(i))
        .collect();
    for i in 0..n {
        for j in first[i]..=i {
            let dot: f64 = (first[i].max(first[j])..j)
                .map(|k| a[i * n + k] * a[j * n + k])
                .sum();
            let v = a[i * n + j] - dot;
            a[i * n + j] = if i == j {
                if !(v.is_finite() && v > 0.0) {
                    return None;
                }
                v.sqrt()
            } else {
                v / a[j * n + j]
            };
        }
    }
    for i in 0..n {
        let dot: f64 = (first[i]..i).map(|k| a[i * n + k] * b[k]).sum();
        b[i] = (b[i] - dot) / a[i * n + i];
    }
    for i in (0..n).rev() {
        let dot: f64 = (i + 1..n)
            .filter(|&k| first[k] <= i)
            .map(|k| a[k * n + i] * b[k])
            .sum();
        b[i] = (b[i] - dot) / a[i * n + i];
    }
    Some(b)
}
