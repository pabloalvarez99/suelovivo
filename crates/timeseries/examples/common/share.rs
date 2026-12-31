//! What the examples that print tables share.

/// Stops before a table of no runs, which would end well having measured
/// nothing.
pub fn some(seeds: u64) {
    assert!(seeds > 0, "no seeds: nothing would be evaluated");
}

/// `n` of `of` in per cent, to be printed. Over nothing there is no share: 0 %
/// would read as a measurement.
pub fn percent(n: usize, of: usize, digits: usize) -> String {
    if of == 0 {
        "no points".into()
    } else {
        format!("{:.digits$} %", 100.0 * n as f64 / of as f64)
    }
}
