//! What the examples that print tables share.

/// `n` of `of` in per cent, to be printed. Over nothing there is no share: 0 %
/// would read as a measurement.
pub fn percent(n: usize, of: usize, digits: usize) -> String {
    if of == 0 {
        "no points".into()
    } else {
        format!("{:.digits$} %", 100.0 * n as f64 / of as f64)
    }
}
