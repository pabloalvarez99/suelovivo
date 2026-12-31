//! Draws a scene: grey shaded relief with one diverging colour scale on top.
//! Only basic arithmetic and square roots, so output is identical everywhere.

use crate::scene::{Layer, decode, holds_a_rate};

/// Below this coherence the radar signal is noise, so no colour is drawn.
pub const MIN_COHERENCE: f64 = 0.3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Wrapped phase: one colour cycle per half wavelength.
    Rings,
    /// Line-of-sight displacement in mm, or rate in mm/year in a series.
    Millimetres,
    /// Shaded relief alone, what the pattern is then drawn over.
    Relief,
}

#[derive(Default)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub pixel_m: f64,
    /// Encoded layers, indexed like [`Layer::ALL`]; empty means absent.
    pub layers: [Vec<u8>; 9],
    /// Days of a series, empty for a pair.
    pub days: Vec<f64>,
    /// Per point, whether its own history holds a rate; filled by
    /// [`Grid::history`]. A point not told of has no rate.
    pub rated: Vec<bool>,
}

const AWAY: [f64; 3] = [33.0, 102.0, 172.0];
const ZERO: [f64; 3] = [247.0, 246.0, 242.0];
const TOWARD: [f64; 3] = [178.0, 62.0, 24.0];
const SEAM: [f64; 3] = [48.0, 30.0, 52.0];

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Diverging scale, `t` in [-1, 1]: blue (away), white, rust (toward).
pub fn diverging(t: f64) -> [f64; 3] {
    let t = t.clamp(-1.0, 1.0);
    if t < 0.0 {
        mix(ZERO, AWAY, -t)
    } else {
        mix(ZERO, TOWARD, t)
    }
}

/// The same hues closed into a cycle, `t` in [-1, 1] turns of pi.
/// Positive `t` means toward the satellite; both ends meet in a dark seam.
pub fn cyclic(t: f64) -> [f64; 3] {
    let a = t.abs().min(1.0);
    let side = if t < 0.0 { AWAY } else { TOWARD };
    if a < 0.5 {
        mix(ZERO, side, a * 2.0)
    } else {
        mix(side, SEAM, a * 2.0 - 1.0)
    }
}

/// Period of the hatching over unknown ground, pixels.
const HATCH: usize = 9;
const DOTS: usize = 6;

/// Whether a movement exceeds its margin as stored and in the whole millimetres
/// the page prints; `stands` in web/src/sentences.ts is the same rule.
fn stands(moved: f64, margin: f64) -> bool {
    moved.abs() > margin && moved.abs().round() > margin.ceil()
}

impl Grid {
    pub fn value(&self, layer: Layer, x: usize, y: usize) -> Option<f64> {
        if x >= self.width || y >= self.height {
            return None;
        }
        decode(layer, &self.layers[layer as usize], y * self.width + x)
    }

    /// Takes note of the dates on which a point of a series was measured, by
    /// their index in `days`.
    pub fn history(&mut self, x: usize, y: usize, measured: impl Fn(usize) -> bool) {
        if x < self.width && y < self.height {
            self.rated.resize(self.width * self.height, false);
            self.rated[y * self.width + x] = holds_a_rate(&self.days, measured);
        }
    }

    /// Hillshade in [0, 1] with the light from the north-west.
    fn shade(&self, x: usize, y: usize) -> f64 {
        let h = |x, y| self.value(Layer::Height, x, y);
        let (x0, x1) = (x.saturating_sub(1), (x + 1).min(self.width - 1));
        let (y0, y1) = (y.saturating_sub(1), (y + 1).min(self.height - 1));
        let slope = |a: Option<f64>, b: Option<f64>, steps: usize| match (a, b) {
            (Some(a), Some(b)) if steps > 0 => (b - a) / (steps as f64 * self.pixel_m),
            _ => 0.0,
        };
        // Vertical exaggeration of 2 keeps gentle terrain readable.
        let east = 2.0 * slope(h(x0, y), h(x1, y), x1 - x0);
        let north = 2.0 * slope(h(x, y1), h(x, y0), y1 - y0);
        let dot = (0.5 * east - 0.5 * north + 0.707) / (east * east + north * north + 1.0).sqrt();
        dot.clamp(0.0, 1.0)
    }

    /// What [`Mode::Millimetres`] draws: a series has a rate instead.
    fn measure(&self) -> Layer {
        if self.layers[Layer::Velocity as usize].is_empty() {
            Layer::Los
        } else {
            Layer::Velocity
        }
    }

    /// Where the margin of what is drawn is, and what multiplies it: a rate
    /// comes with its interval, a displacement with one sigma.
    fn margin_layer(&self) -> (Layer, f64) {
        match self.measure() {
            Layer::Velocity => (Layer::VelocityCi95, 1.0),
            _ => (Layer::Sigma, 2.0),
        }
    }

    /// The 95 % margin at a point. None if it is not above zero, or if it is of
    /// a rate and the history of the point does not hold one.
    fn margin(&self, x: usize, y: usize) -> Option<f64> {
        let (layer, factor) = self.margin_layer();
        let rated = || x < self.width && self.rated.get(y * self.width + x) == Some(&true);
        if layer == Layer::VelocityCi95 && !rated() {
            return None;
        }
        let margin = self.value(layer, x, y).filter(|&m| m > 0.0)?;
        Some(factor * margin)
    }

    /// The value at a point and its 95 % margin. None without a margin: a
    /// figure that nothing bounds is missing data, not still ground.
    fn measured(&self, x: usize, y: usize) -> Option<(f64, f64)> {
        Some((self.value(self.measure(), x, y)?, self.margin(x, y)?))
    }

    /// The movement [`Mode::Millimetres`] paints in colour at a point. None if
    /// the signal is noise or the movement does not stand above its margin.
    pub fn painted(&self, x: usize, y: usize) -> Option<f64> {
        let (v, margin) = self.measured(x, y)?;
        (self.trusted(x, y) && stands(v, margin)).then_some(v)
    }

    /// Whether [`Mode::Millimetres`] dots a point: measured, within its margin.
    /// It is what reads as still.
    pub fn dotted(&self, x: usize, y: usize) -> bool {
        self.trusted(x, y) && self.measured(x, y).is_some() && self.painted(x, y).is_none()
    }

    /// Largest absolute value coloured among coherent pixels.
    pub fn range_mm(&self) -> f64 {
        let mut max = 0.0_f64;
        for y in 0..self.height {
            for x in 0..self.width {
                if let Some(v) = self.painted(x, y) {
                    max = max.max(v.abs());
                }
            }
        }
        max
    }

    /// Widest 95 % margin among coherent pixels of what is drawn, mm (mm per
    /// year for a series): no value on the map is less certain than this. Zero
    /// if the scene carries margins and none is above zero; NaN if it carries
    /// no margin at all.
    pub fn margin_mm(&self) -> f64 {
        let (layer, _) = self.margin_layer();
        if self.layers[layer as usize].is_empty() {
            return f64::NAN;
        }
        let mut max = 0.0_f64;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.trusted(x, y)
                    && let Some(margin) = self.margin(x, y)
                {
                    max = max.max(margin);
                }
            }
        }
        max
    }

    /// Whether a point may be drawn in rings: the scene has no margins at all,
    /// or this point has one above zero.
    fn bounded(&self, x: usize, y: usize) -> bool {
        let (layer, _) = self.margin_layer();
        self.layers[layer as usize].is_empty() || self.margin(x, y).is_some()
    }

    fn trusted(&self, x: usize, y: usize) -> bool {
        self.value(Layer::Coherence, x, y)
            .is_some_and(|c| c >= MIN_COHERENCE)
    }

    /// RGBA pixels, row by row.
    pub fn render(&self, mode: Mode) -> Vec<u8> {
        let range = self.range_mm().max(1.0);
        let mut out = Vec::with_capacity(self.width * self.height * 4);
        for y in 0..self.height {
            for x in 0..self.width {
                let light = self.shade(x, y);
                let colour = match mode {
                    // Phase falls as ground approaches, hence the minus sign.
                    Mode::Rings => self
                        .value(Layer::Phase, x, y)
                        .filter(|_| self.bounded(x, y))
                        .map(|p| cyclic(-p / std::f64::consts::PI)),
                    Mode::Millimetres => self.painted(x, y).map(|v| diverging(v / range)),
                    Mode::Relief => None,
                };
                let rgb = match colour {
                    Some(c) if self.trusted(x, y) => c.map(|v| v * (0.55 + 0.5 * light)),
                    // Measured but within its margin: dotted, neither a
                    // direction nor the hatching of no measurement.
                    _ if mode == Mode::Millimetres && self.dotted(x, y) => {
                        let dot = x % DOTS < 2 && y % DOTS < 2;
                        [(190.0 + 60.0 * light) * if dot { 0.4 } else { 1.0 }; 3]
                    }
                    // Unknown is hatched, so that it cannot pass for still.
                    // The relief alone claims nothing and stays plain.
                    _ => {
                        let stripe = mode != Mode::Relief && (x + y) % HATCH < HATCH / 3;
                        [(60.0 + 160.0 * light) * if stripe { 0.45 } else { 1.0 }; 3]
                    }
                };
                out.extend(rgb.map(|v| v.round().clamp(0.0, 255.0) as u8));
                // Outside the radar footprint there is nothing to draw.
                let inside = self.value(Layer::Height, x, y).is_some();
                out.push(if inside { 255 } else { 0 });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::encode;

    fn flat(coherence: f32) -> Grid {
        let mut g = Grid {
            width: 3,
            height: 1,
            pixel_m: 100.0,
            ..Grid::default()
        };
        g.layers[Layer::Los as usize] = encode(Layer::Los, &[-20.0, 0.0, 10.0]);
        g.layers[Layer::Coherence as usize] = encode(Layer::Coherence, &[coherence; 3]);
        g.layers[Layer::Height as usize] = encode(Layer::Height, &[500.0; 3]);
        g.layers[Layer::Sigma as usize] = encode(Layer::Sigma, &[1.0; 3]);
        g
    }

    #[test]
    fn a_value_without_a_margin_is_hatched_not_still() {
        let mut g = flat(0.9);
        g.width = 18;
        g.layers[Layer::Los as usize] = encode(Layer::Los, &[10.0; 18]);
        g.layers[Layer::Coherence as usize] = encode(Layer::Coherence, &[0.9; 18]);
        g.layers[Layer::Height as usize] = encode(Layer::Height, &[500.0; 18]);
        let greys = |g: &Grid| {
            g.render(Mode::Millimetres)
                .chunks(4)
                .filter(|p| p[0] == p[1] && p[1] == p[2])
                .count()
        };
        g.layers[Layer::Sigma as usize] = encode(Layer::Sigma, &[1.0; 18]);
        assert_eq!(greys(&g), 0);
        for none in [0.0, f32::NAN, f32::INFINITY] {
            g.layers[Layer::Sigma as usize] = encode(Layer::Sigma, &[none; 18]);
            assert_eq!(greys(&g), 18, "{none}");
        }
    }

    #[test]
    fn away_is_blue_and_toward_is_warm() {
        let px = flat(0.9).render(Mode::Millimetres);
        assert!(px[2] > px[0], "away from the satellite is blue");
        assert!(px[8] > px[10], "toward the satellite is warm");
        assert_eq!(flat(0.9).range_mm(), 20.0);
    }

    #[test]
    fn noise_is_drawn_grey_and_does_not_set_the_scale() {
        let g = flat(0.1);
        for px in g.render(Mode::Millimetres).chunks(4) {
            assert!(px[0] == px[1] && px[1] == px[2]);
        }
        assert_eq!(g.range_mm(), 0.0);
        assert_eq!(g.margin_mm(), 0.0);
    }

    /// Every point measured on the dates for which `measured` holds.
    fn told(g: &mut Grid, days: &[f64], measured: impl Fn(usize) -> bool) {
        g.days = days.to_vec();
        for y in 0..g.height {
            for x in 0..g.width {
                g.history(x, y, &measured);
            }
        }
    }

    const YEAR: [f64; 5] = [0.0, 90.0, 180.0, 270.0, 360.0];

    #[test]
    fn a_series_quotes_the_interval_of_its_rate() {
        let mut g = flat(0.9);
        g.layers[Layer::Sigma as usize] = encode(Layer::Sigma, &[1.0; 3]);
        assert_eq!(g.margin_mm(), 2.0);
        g.layers[Layer::Velocity as usize] = encode(Layer::Velocity, &[-20.0, 0.0, 10.0]);
        g.layers[Layer::VelocityCi95 as usize] = encode(Layer::VelocityCi95, &[3.0, 6.0, 4.0]);
        // No rate before the history of a point is known.
        g.days = YEAR.to_vec();
        assert_eq!(g.range_mm(), 0.0);
        told(&mut g, &YEAR, |_| true);
        assert_eq!(g.margin_mm(), 6.0);
        assert_eq!(g.range_mm(), 20.0);
        // Nor from a history too short, of too few dates, or without its last.
        let short = [0.0, 12.0, 24.0, 36.0, 48.0];
        for (days, lost) in [
            (&YEAR[..], 4),
            (&YEAR[..], 2),
            (&short[..], 9),
            (&[0.0, 180.0, 360.0][..], 9),
        ] {
            told(&mut g, days, |d| d != lost);
            assert_eq!(g.margin_mm(), 0.0, "{days:?} without {lost}");
            assert_eq!(g.range_mm(), 0.0, "{days:?} without {lost}");
        }
    }

    #[test]
    fn unknown_ground_is_hatched_and_the_relief_is_not() {
        let mut g = flat(0.1);
        g.width = 18;
        g.layers[Layer::Los as usize] = encode(Layer::Los, &[0.0; 18]);
        g.layers[Layer::Coherence as usize] = encode(Layer::Coherence, &[0.1; 18]);
        g.layers[Layer::Height as usize] = encode(Layer::Height, &[500.0; 18]);
        let greys = |mode| {
            let mut v: Vec<u8> = g.render(mode).chunks(4).map(|p| p[0]).collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        assert_eq!(greys(Mode::Millimetres).len(), 2);
        assert_eq!(greys(Mode::Rings).len(), 2);
        assert_eq!(greys(Mode::Relief).len(), 1);
    }

    #[test]
    fn only_what_exceeds_its_margin_is_coloured() {
        const SIDE: usize = 18;
        // Margin of 4.9 mm, printed as 5: 5.4 prints as 5 and does not stand.
        let draw = |velocity: f32, ci95: f32| {
            let mut g = flat(0.9);
            (g.width, g.height) = (SIDE, SIDE);
            told(&mut g, &YEAR, |_| true);
            let n = SIDE * SIDE;
            g.layers[Layer::Velocity as usize] = encode(Layer::Velocity, &vec![velocity; n]);
            g.layers[Layer::VelocityCi95 as usize] = encode(Layer::VelocityCi95, &vec![ci95; n]);
            g.layers[Layer::Coherence as usize] = encode(Layer::Coherence, &vec![0.9; n]);
            g.layers[Layer::Height as usize] = encode(Layer::Height, &vec![500.0; n]);
            g.render(Mode::Millimetres)
        };
        let coloured = |px: &[u8]| px.chunks(4).any(|p| p[0] != p[1] || p[1] != p[2]);
        let unmeasured = draw(0.0, f32::NAN);
        for v in [0.0, 3.0, -3.0, 4.9, 5.4, -5.4] {
            let faint = draw(v, 4.9);
            assert!(!coloured(&faint), "{v} is coloured");
            assert_ne!(faint, unmeasured, "{v} looks like no measurement");
        }
        for v in [5.6, -5.6, 20.0] {
            assert!(coloured(&draw(v, 4.9)), "{v} is not coloured");
        }
        assert!(!coloured(&unmeasured));
    }

    #[test]
    fn rings_are_not_drawn_without_a_margin_above_zero() {
        let mut g = flat(0.9);
        g.layers[Layer::Phase as usize] = encode(Layer::Phase, &[1.0; 3]);
        let coloured = |g: &Grid| {
            g.render(Mode::Rings)
                .chunks(4)
                .any(|p| p[0] != p[1] || p[1] != p[2])
        };
        assert!(coloured(&g));
        for sigma in [0.0, f32::NAN] {
            g.layers[Layer::Sigma as usize] = encode(Layer::Sigma, &[sigma; 3]);
            assert!(!coloured(&g), "rings drawn with a margin of {sigma}");
            assert_eq!(g.margin_mm(), 0.0);
        }
        // A scene that never had margins still shows its interferogram.
        g.layers[Layer::Sigma as usize] = Vec::new();
        assert!(coloured(&g));
        assert!(g.margin_mm().is_nan());
    }

    #[test]
    fn cycle_closes() {
        assert_eq!(cyclic(1.0), cyclic(-1.0));
    }

    /// Direction must survive colour blindness. Each matrix is Machado, Oliveira
    /// and Fernandes (2009) at full severity, applied to linear RGB; distances
    /// are in Oklab (Ottosson, 2020), where about 0.02 is just noticeable.
    #[test]
    fn toward_and_away_stay_apart_for_colour_blind_eyes() {
        const EYES: [(&str, [[f64; 3]; 3]); 4] = [
            (
                "typical",
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            ),
            (
                "protan",
                [
                    [0.152286, 1.052583, -0.204868],
                    [0.114503, 0.786281, 0.099216],
                    [-0.003882, -0.048116, 1.051998],
                ],
            ),
            (
                "deutan",
                [
                    [0.367322, 0.860646, -0.227968],
                    [0.280085, 0.672501, 0.047413],
                    [-0.011820, 0.042940, 0.968881],
                ],
            ),
            (
                "tritan",
                [
                    [1.255528, -0.076749, -0.178779],
                    [-0.078411, 0.930809, 0.147602],
                    [0.004733, 0.691367, 0.303900],
                ],
            ),
        ];
        let oklab = |rgb: [f64; 3], eye: [[f64; 3]; 3]| {
            let linear = rgb.map(|v| {
                let v = v / 255.0;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            });
            let dot = |row: [f64; 3], v: [f64; 3]| row[0] * v[0] + row[1] * v[1] + row[2] * v[2];
            let seen = eye.map(|row| dot(row, linear).clamp(0.0, 1.0));
            let lms = [
                [0.4122214708, 0.5363325363, 0.0514459929],
                [0.2119034982, 0.6806995451, 0.1073969566],
                [0.0883024619, 0.2817188376, 0.6299787005],
            ]
            .map(|row| dot(row, seen).cbrt());
            [
                [0.2104542553, 0.7936177850, -0.0040720468],
                [1.9779984951, -2.4285922050, 0.4505937099],
                [0.0259040371, 0.7827717662, -0.8086757660],
            ]
            .map(|row| dot(row, lms))
        };
        let apart =
            |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
        for (name, eye) in EYES {
            for t in [0.25, 0.5, 0.75, 1.0] {
                let toward = oklab(diverging(t), eye);
                let away = oklab(diverging(-t), eye);
                let still = oklab(diverging(0.0), eye);
                assert!(
                    apart(toward, away) > 0.05,
                    "{name} {t}: {}",
                    apart(toward, away)
                );
                assert!(apart(toward, still) > 0.05, "{name} {t} against still");
                assert!(apart(away, still) > 0.05, "{name} {t} against still");
            }
        }
    }
}
