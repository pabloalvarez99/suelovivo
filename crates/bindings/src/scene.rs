//! Scene format v1: a JSON manifest plus quantized little-endian layers.
//! Row 0 is north, column 0 is west.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

use suelovivo_types::MIN_RATE_DATES;

/// Integer encoding of one layer. Each one reserves a value for "no data".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dtype {
    I16,
    U16,
    U8,
}

/// The layers a scene can carry; v2 (time series) adds the last four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Phase,
    Los,
    Sigma,
    Coherence,
    Height,
    Velocity,
    VelocityCi95,
    Used,
    Misfit,
}

impl Layer {
    pub const ALL: [Layer; 9] = [
        Layer::Phase,
        Layer::Los,
        Layer::Sigma,
        Layer::Coherence,
        Layer::Height,
        Layer::Velocity,
        Layer::VelocityCi95,
        Layer::Used,
        Layer::Misfit,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Phase => "phase",
            Layer::Los => "los",
            Layer::Sigma => "sigma",
            Layer::Coherence => "coherence",
            Layer::Height => "height",
            Layer::Velocity => "velocity",
            Layer::VelocityCi95 => "velocity_ci95",
            Layer::Used => "used",
            Layer::Misfit => "misfit",
        }
    }

    pub fn dtype(self) -> Dtype {
        match self {
            Layer::Phase | Layer::Los | Layer::Height | Layer::Velocity => Dtype::I16,
            Layer::Sigma | Layer::VelocityCi95 | Layer::Misfit => Dtype::U16,
            Layer::Coherence | Layer::Used => Dtype::U8,
        }
    }

    /// Physical units per stored step: rad, mm, unitless, m, mm/year, dates.
    pub fn scale(self) -> f64 {
        match self {
            Layer::Phase => 0.0001,
            Layer::Los | Layer::Sigma | Layer::Velocity | Layer::VelocityCi95 | Layer::Misfit => {
                0.1
            }
            Layer::Coherence => 1.0 / 254.0,
            Layer::Height | Layer::Used => 1.0,
        }
    }
}

impl Dtype {
    pub fn name(self) -> &'static str {
        match self {
            Dtype::I16 => "i16",
            Dtype::U16 => "u16",
            Dtype::U8 => "u8",
        }
    }

    pub fn bytes(self) -> usize {
        match self {
            Dtype::U8 => 1,
            Dtype::I16 | Dtype::U16 => 2,
        }
    }
}

/// Steps that hold a margin: the fewest that read back, in `f32`, no narrower
/// than `v`. This is the one place that rounds a margin to be stored.
fn margin_steps(v: f32, scale: f64) -> f64 {
    let down = (f64::from(v) / scale).floor().max(1.0);
    if (down * scale) as f32 >= v {
        down
    } else {
        down + 1.0
    }
}

/// Quantizes physical values. Non-finite values become "no data"; values out
/// of range saturate, never reaching the "no data" code.
pub fn encode(layer: Layer, values: &[f32]) -> Vec<u8> {
    let scale = layer.scale();
    let mut out = Vec::with_capacity(values.len() * layer.dtype().bytes());
    for &v in values {
        // A margin is never rounded down, and a margin of zero is no data.
        let margin = matches!(layer, Layer::Sigma | Layer::VelocityCi95);
        let q = if margin {
            margin_steps(v, scale)
        } else {
            (f64::from(v) / scale).round()
        };
        let missing = !v.is_finite() || (margin && v <= 0.0);
        match layer.dtype() {
            Dtype::I16 => {
                let c = if missing {
                    i16::MIN
                } else {
                    q.clamp(-32767.0, 32767.0) as i16
                };
                out.extend_from_slice(&c.to_le_bytes());
            }
            Dtype::U16 => {
                let c = if missing {
                    u16::MAX
                } else {
                    q.clamp(0.0, 65534.0) as u16
                };
                out.extend_from_slice(&c.to_le_bytes());
            }
            Dtype::U8 => out.push(if missing {
                u8::MAX
            } else {
                q.clamp(0.0, 254.0) as u8
            }),
        }
    }
    out
}

/// Value of pixel `i`, or `None` if it is missing or out of bounds.
pub fn decode(layer: Layer, bytes: &[u8], i: usize) -> Option<f64> {
    let n = layer.dtype().bytes();
    let raw = bytes.get(i.checked_mul(n)?..)?.get(..n)?;
    let q = match layer.dtype() {
        Dtype::I16 => {
            let c = i16::from_le_bytes([raw[0], raw[1]]);
            (c != i16::MIN).then(|| f64::from(c))?
        }
        Dtype::U16 => {
            let c = u16::from_le_bytes([raw[0], raw[1]]);
            (c != u16::MAX).then(|| f64::from(c))?
        }
        Dtype::U8 => (raw[0] != u8::MAX).then(|| f64::from(raw[0]))?,
    };
    Some(q * layer.scale())
}

/// Side of the square tiles the time series is published in.
pub const TILE: usize = 64;

/// Days a history must span to have a rate: `MIN_RATE_DAYS` of
/// `suelovivo-timeseries`, which a test holds equal to this one.
pub const MIN_RATE_DAYS: f64 = 360.0;

/// Whether the dates of a series may be shown: three or more, increasing, each
/// with a margin. Only the first is exact, being zero by definition.
/// `refusal` in web/src/gate.ts is held to this by its tests.
pub fn dated(days: &[f64], sigma_date: &[f64]) -> bool {
    days.len() >= 3
        && sigma_date.len() == days.len()
        && days.iter().chain(sigma_date).all(|v| v.is_finite())
        && days.windows(2).all(|w| w[0] < w[1])
        && sigma_date[0] >= 0.0
        && sigma_date[1..].iter().all(|&s| s > 0.0)
}

/// Whether the history of one point holds a rate: enough dates measured, far
/// enough apart, and the last date of the series among them. `measured` says of
/// a date, by its index in `days`, whether the point has a value then. The one
/// rule of the writer and the map; `rateText` in web/src/sentences.ts is held to
/// it by web/test/same-rule.test.mjs.
pub fn holds_a_rate(days: &[f64], measured: impl Fn(usize) -> bool) -> bool {
    let mut seen = (0..days.len()).filter(|&d| measured(d));
    let Some(first) = seen.next() else {
        return false;
    };
    let (count, last) = seen.fold((1, first), |(n, _), d| (n + 1, d));
    count >= MIN_RATE_DATES && days[last] - days[first] >= MIN_RATE_DAYS && last + 1 == days.len()
}

/// The history of every pixel of a v2 scene.
pub struct Stack {
    /// Days since the first acquisition.
    pub days: Vec<f64>,
    /// One standard deviation of each date in the reference area, mm: a floor
    /// for the margin elsewhere. Zero for the first date by construction.
    pub sigma_date: Vec<f64>,
    /// One raster per date, mm along the line of sight.
    pub displacement: Vec<Vec<f32>>,
}

/// Where the values come from, which decides what the page may claim.
pub enum Source {
    /// Invented by a program; has no place and no date.
    Synthetic,
    Observed {
        /// Acquisition times of the reference and secondary passes, UTC,
        /// as `YYYY-MM-DDTHH:MM:SSZ`.
        dates: [String; 2],
        /// West, south, east, north, WGS84 degrees.
        bounds: [f64; 4],
        validation: Validation,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Validation {
    None,
    Gps,
    GpsAndGeologist,
}

/// A scene in memory, in physical units.
pub struct Scene {
    pub id: String,
    pub source: Source,
    pub title_es: String,
    pub title_en: String,
    pub width: usize,
    pub height: usize,
    pub pixel_m: f64,
    pub wavelength_m: f64,
    pub los_enu: [f64; 3],
    pub attribution: Vec<String>,
    /// Pixel and radius (m) of the area whose movement is taken as zero.
    pub reference: Option<(usize, usize, f64)>,
    pub layers: Vec<(Layer, Vec<f32>)>,
    /// Present in a time series (v2) scene.
    pub stack: Option<Stack>,
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Scene {
    /// Refuses a scene the page would show wrongly.
    fn check(&self) -> Result<(), &'static str> {
        let has = |l: Layer| self.layers.iter().any(|(k, _)| *k == l);
        if !(has(Layer::Coherence) && has(Layer::Height)) {
            return Err("coherence and height are required");
        }
        match &self.stack {
            None if !has(Layer::Phase) => return Err("a pair scene needs its phase"),
            None => {}
            Some(stack) => {
                if !(has(Layer::Velocity) && has(Layer::VelocityCi95) && has(Layer::Used)) {
                    return Err("a series needs rate, its margin and dates used");
                }
                if matches!(self.source, Source::Observed { .. }) {
                    return Err("observed series are not supported yet");
                }
                if stack.displacement.len() != stack.days.len()
                    || !dated(&stack.days, &stack.sigma_date)
                {
                    return Err("series needs three or more increasing dates, each with a margin");
                }
                if self.reference.is_none() {
                    return Err("a series needs a reference area");
                }
            }
        }
        if has(Layer::Los) != has(Layer::Sigma) {
            return Err("displacement and its margin go together");
        }
        match self.reference {
            Some((x, y, r)) if x < self.width && y < self.height && r > 0.0 && r.is_finite() => {}
            None if !has(Layer::Los) && self.stack.is_none() => {}
            _ => return Err("displacement needs a reference area inside the map"),
        }
        let cells = self.width.checked_mul(self.height);
        let dates = self.stack.iter().flat_map(|s| &s.displacement);
        if self.layers.iter().any(|(_, v)| Some(v.len()) != cells)
            || dates.into_iter().any(|v| Some(v.len()) != cells)
        {
            return Err("layer size does not match the grid");
        }
        if let Some(stack) = &self.stack {
            let rates = self.layers.iter().filter(|(l, _)| *l == Layer::Velocity);
            for (k, _) in rates
                .flat_map(|(_, v)| v.iter().enumerate())
                .filter(|(_, v)| v.is_finite())
            {
                let seen = |d: usize| stack.displacement[d][k].is_finite();
                if !holds_a_rate(&stack.days, seen) {
                    return Err(
                        "a rate needs five dates, a year of history and its last date measured",
                    );
                }
            }
        }
        let numbers = [self.pixel_m, self.wavelength_m];
        if !numbers.iter().all(|v| v.is_finite() && *v > 0.0)
            || !self.los_enu.iter().all(|v| v.is_finite())
        {
            return Err("pixel size, wavelength and view direction must be numbers");
        }
        if let Source::Observed { dates, bounds, .. } = &self.source {
            let [west, south, east, north] = *bounds;
            if !(west < east && south < north) || !bounds.iter().all(|v| v.is_finite()) {
                return Err("bounds must be west, south, east, north");
            }
            if dates.iter().any(|d| d.len() != 20 || !d.ends_with('Z')) {
                return Err("dates must be YYYY-MM-DDTHH:MM:SSZ");
            }
            if self.attribution.is_empty() {
                return Err("observed data needs attribution");
            }
        }
        Ok(())
    }

    /// Writes `scene.json` and one file per layer.
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        self.check()
            .map_err(|m| io::Error::new(io::ErrorKind::InvalidInput, m))?;
        fs::create_dir_all(dir)?;
        let mut layers = Vec::new();
        for (layer, values) in &self.layers {
            let file = format!("{}.{}", layer.name(), layer.dtype().name());
            fs::write(dir.join(&file), encode(*layer, values))?;
            layers.push(format!(
                "    \"{}\": {{\"file\": \"{file}\", \"dtype\": \"{}\", \"scale\": {}, \"offset\": 0}}",
                layer.name(),
                layer.dtype().name(),
                layer.scale()
            ));
        }
        let reference = self.reference.map_or("null".to_owned(), |(x, y, r)| {
            format!("{{\"x\": {x}, \"y\": {y}, \"radius_m\": {r}}}")
        });
        let attribution: Vec<String> = self.attribution.iter().map(|a| quote(a)).collect();
        let [e, n, u] = self.los_enu;
        let (kind, bounds, dates, validation) = match &self.source {
            Source::Synthetic => ("synthetic", "null".to_owned(), String::new(), "none"),
            Source::Observed {
                dates,
                bounds: [w, s, e, n],
                validation,
            } => (
                "observed",
                format!("[{w}, {s}, {e}, {n}]"),
                format!("{}, {}", quote(&dates[0]), quote(&dates[1])),
                match validation {
                    Validation::None => "none",
                    Validation::Gps => "gps",
                    Validation::GpsAndGeologist => "gps+geologist",
                },
            ),
        };
        let (version, series) = match &self.stack {
            None => (1, String::new()),
            Some(stack) => {
                self.write_tiles(dir, stack)?;
                let list = |v: &[f64]| {
                    let items: Vec<String> = v.iter().map(f64::to_string).collect();
                    items.join(", ")
                };
                (
                    2,
                    format!(
                        "  \"component\": \"los\",\n  \"days\": [{}],\n  \"sigma_date\": [{}],\n  \
                         \"series\": {{\"dtype\": \"i16\", \"scale\": {}, \"tile\": {TILE}}},\n",
                        list(&stack.days),
                        list(&stack.sigma_date),
                        Layer::Los.scale(),
                    ),
                )
            }
        };
        let json = format!(
            "{{\n  \"version\": {version},\n{series}\n  \"id\": {},\n  \"kind\": \"{kind}\",\n  \
             \"title\": {{\"es\": {}, \"en\": {}}},\n  \"width\": {}, \"height\": {},\n  \
             \"pixel_m\": {},\n  \"bounds\": {bounds},\n  \"wavelength_m\": {},\n  \
             \"dates\": [{dates}],\n  \"los_enu\": [{e}, {n}, {u}],\n  \"validation\": \"{validation}\",\n  \
             \"attribution\": [{}],\n  \"reference\": {reference},\n  \"layers\": {{\n{}\n  }}\n}}\n",
            quote(&self.id),
            quote(&self.title_es),
            quote(&self.title_en),
            self.width,
            self.height,
            self.pixel_m,
            self.wavelength_m,
            attribution.join(", "),
            layers.join(",\n"),
        );
        fs::write(dir.join("scene.json"), json)
    }

    /// One file per tile, `series/<tx>_<ty>.i16`, ordered date, row, column.
    /// Tiles on the right and bottom edges are cropped to the grid.
    fn write_tiles(&self, dir: &Path, stack: &Stack) -> io::Result<()> {
        let series = dir.join("series");
        fs::create_dir_all(&series)?;
        for ty in 0..self.height.div_ceil(TILE) {
            for tx in 0..self.width.div_ceil(TILE) {
                let mut values = Vec::new();
                for date in &stack.displacement {
                    for y in ty * TILE..self.height.min((ty + 1) * TILE) {
                        let row = y * self.width;
                        let end = self.width.min((tx + 1) * TILE);
                        values.extend_from_slice(&date[row + tx * TILE..row + end]);
                    }
                }
                fs::write(
                    series.join(format!("{tx}_{ty}.i16")),
                    encode(Layer::Los, &values),
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        Scene {
            id: "test".into(),
            source: Source::Synthetic,
            title_es: "Prueba".into(),
            title_en: "Test".into(),
            width: 2,
            height: 2,
            pixel_m: 100.0,
            wavelength_m: 0.0555,
            los_enu: [0.6, -0.1, 0.8],
            attribution: Vec::new(),
            reference: Some((0, 0, 100.0)),
            stack: None,
            layers: Layer::ALL.map(|l| (l, vec![0.5; 4])).to_vec(),
        }
    }

    #[test]
    fn a_scene_that_would_mislead_is_refused() {
        let mut s = scene();
        assert_eq!(s.check(), Ok(()));
        s.source = Source::Observed {
            dates: ["2015-08-24T10:00:00Z".into(), "2015-09-17T10:00:00Z".into()],
            bounds: [-72.0, -32.0, -71.0, -31.0],
            validation: Validation::None,
        };
        assert!(s.check().is_err(), "observed data without attribution");
        s.attribution
            .push("Contains modified Copernicus Sentinel data 2015".into());
        assert_eq!(s.check(), Ok(()));
        s.layers.retain(|(l, _)| *l != Layer::Sigma);
        assert!(s.check().is_err(), "millimetres without a margin");
    }

    #[test]
    fn a_rate_its_history_cannot_hold_is_refused() {
        let series = |days: &[f64], measured: &[bool], rate: f32| {
            let value = |&seen: &bool| vec![if seen { 1.0 } else { f32::NAN }; 4];
            let mut s = scene();
            for (_, v) in s.layers.iter_mut().filter(|(l, _)| *l == Layer::Velocity) {
                *v = vec![f32::NAN, f32::NAN, f32::NAN, rate];
            }
            s.stack = Some(Stack {
                days: days.to_vec(),
                sigma_date: (0..days.len()).map(|d| d.min(1) as f64).collect(),
                displacement: measured.iter().map(value).collect(),
            });
            s.check()
        };
        const N: bool = false;
        const Y: bool = true;
        let year = [0.0, 90.0, 180.0, 270.0, 360.0];
        let longer = [0.0, 90.0, 180.0, 270.0, 360.0, 450.0];
        assert_eq!(series(&year, &[Y; 5], 20.0), Ok(()));
        assert_eq!(series(&longer, &[N, Y, Y, Y, Y, Y], 20.0), Ok(()));
        for (days, measured) in [
            (&[0.0, 180.0, 360.0][..], &[Y; 3][..]),
            (&[0.0, 120.0, 240.0, 360.0], &[Y; 4]),
            (&year, &[Y, Y, N, Y, Y]),
            (&[0.0, 12.0, 24.0, 36.0, 48.0], &[Y; 5]),
            (&[0.0, 90.0, 180.0, 270.0, 359.9], &[Y; 5]),
            (&longer, &[Y, Y, Y, Y, Y, N]),
        ] {
            assert!(
                series(days, measured, 20.0).is_err(),
                "{days:?} {measured:?}"
            );
            // Without a rate the same history may be shown.
            assert_eq!(series(days, measured, f32::NAN), Ok(()));
        }
    }

    #[test]
    fn a_rate_needs_the_days_the_library_asks_for() {
        assert_eq!(MIN_RATE_DAYS, suelovivo_timeseries::MIN_RATE_DAYS);
    }

    #[test]
    fn round_trip_stays_within_half_a_step() {
        for layer in Layer::ALL {
            let margin = matches!(layer, Layer::Sigma | Layer::VelocityCi95);
            let values: Vec<f32> = (1..200).map(|i| i as f32 * 0.0049).collect();
            let bytes = encode(layer, &values);
            for (i, &v) in values.iter().enumerate() {
                let got = decode(layer, &bytes, i).unwrap();
                let off = got - f64::from(v);
                if margin {
                    assert!(got as f32 >= v && off <= layer.scale() + 1e-7);
                } else {
                    assert!(off.abs() <= layer.scale() * 0.5 + 1e-7);
                }
            }
        }
    }

    #[test]
    fn a_margin_is_never_rounded_down_and_never_written_as_zero() {
        for layer in [Layer::Sigma, Layer::VelocityCi95] {
            let bytes = encode(layer, &[0.0, -1.0, 0.001, 0.14, 0.3]);
            assert_eq!(decode(layer, &bytes, 0), None);
            assert_eq!(decode(layer, &bytes, 1), None);
            for (i, want) in [(2, 0.1), (3, 0.2), (4, 0.3)] {
                assert!(
                    (decode(layer, &bytes, i).unwrap() - want).abs() < 1e-9,
                    "{i}"
                );
            }
        }
    }

    /// Every margin a layer can hold and its two neighbours in `f32`. Between
    /// them the code does not change, so this covers every margin that fits.
    #[test]
    fn no_stored_margin_is_narrower_than_the_one_given() {
        for layer in [Layer::Sigma, Layer::VelocityCi95] {
            let exact: Vec<f32> = (1..u16::MAX)
                .map(|q| (f64::from(q) * layer.scale()) as f32)
                .collect();
            let read = |values: &[f32]| -> Vec<f32> {
                let bytes = encode(layer, values);
                let back = |i| decode(layer, &bytes, i).expect("it fits") as f32;
                (0..values.len()).map(back).collect()
            };
            // What is a whole number of steps already comes back the same.
            assert_eq!(read(&exact), exact);
            let below: Vec<f32> = exact.iter().map(|v| v.next_down()).collect();
            assert_eq!(read(&below), exact);
            let above: Vec<f32> = exact.iter().map(|v| v.next_up()).collect();
            let last = above.len() - 1;
            assert_eq!(read(&above[..last]), exact[1..]);
        }
        // Printed as 5, it let a rate of 5.5 mm a year be said.
        let bytes = encode(Layer::VelocityCi95, &[5.000_005]);
        assert!(decode(Layer::VelocityCi95, &bytes, 0).unwrap() > 5.0);
    }

    #[test]
    fn missing_and_saturated_values_stay_distinct() {
        for layer in Layer::ALL {
            let bytes = encode(layer, &[f32::NAN, f32::INFINITY, 1e9]);
            assert_eq!(decode(layer, &bytes, 0), None);
            assert_eq!(decode(layer, &bytes, 1), None);
            assert!(decode(layer, &bytes, 2).is_some());
            assert_eq!(decode(layer, &bytes, 3), None);
        }
    }
}
