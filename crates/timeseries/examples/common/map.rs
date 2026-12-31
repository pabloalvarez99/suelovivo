//! What the page would paint of a rate, asked of the page's own code.

use suelovivo_bindings::render::Grid;
use suelovivo_bindings::scene::{Layer, encode};
use suelovivo_types::Raster;

/// The layers the page would be given for these rates, so that its own code says
/// what it paints: millimetres rounded to be stored, and grey where the mean
/// coherence is noise, the history too short or the margin unknown.
pub fn map(
    days: &[f64],
    rate: &Raster<f32>,
    ci95: &Raster<f32>,
    coherence: &[Raster<f32>],
) -> Grid {
    let mut grid = Grid {
        width: rate.width,
        height: rate.height,
        days: days.to_vec(),
        ..Grid::default()
    };
    let millimetres = |r: &Raster<f32>| r.data.iter().map(|v| v * 1000.0).collect::<Vec<f32>>();
    let mean: Vec<f32> = (0..rate.data.len())
        .map(|k| coherence.iter().map(|c| c.data[k]).sum::<f32>() / coherence.len() as f32)
        .collect();
    for (layer, values) in [
        (Layer::Velocity, millimetres(rate)),
        (Layer::VelocityCi95, millimetres(ci95)),
        (Layer::Coherence, mean),
    ] {
        grid.layers[layer as usize] = encode(layer, &values);
    }
    grid
}
