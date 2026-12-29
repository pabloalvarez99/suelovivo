//! Scene format v1: a JSON manifest plus quantized little-endian layers.
//! Row 0 is north, column 0 is west.

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// Integer encoding of one layer. Each one reserves a value for "no data".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dtype {
    I16,
    U16,
    U8,
}

/// The layers a v1 scene can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Phase,
    Los,
    Sigma,
    Coherence,
    Height,
}

impl Layer {
    pub const ALL: [Layer; 5] = [
        Layer::Phase,
        Layer::Los,
        Layer::Sigma,
        Layer::Coherence,
        Layer::Height,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Layer::Phase => "phase",
            Layer::Los => "los",
            Layer::Sigma => "sigma",
            Layer::Coherence => "coherence",
            Layer::Height => "height",
        }
    }

    pub fn dtype(self) -> Dtype {
        match self {
            Layer::Phase | Layer::Los | Layer::Height => Dtype::I16,
            Layer::Sigma => Dtype::U16,
            Layer::Coherence => Dtype::U8,
        }
    }

    /// Physical units per stored step: rad, mm, mm, unitless, metres.
    pub fn scale(self) -> f64 {
        match self {
            Layer::Phase => 0.0001,
            Layer::Los | Layer::Sigma => 0.1,
            Layer::Coherence => 1.0 / 254.0,
            Layer::Height => 1.0,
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

/// Quantizes physical values. Non-finite values become "no data"; values out
/// of range saturate, never reaching the "no data" code.
pub fn encode(layer: Layer, values: &[f32]) -> Vec<u8> {
    let scale = layer.scale();
    let mut out = Vec::with_capacity(values.len() * layer.dtype().bytes());
    for &v in values {
        let q = (f64::from(v) / scale).round();
        let missing = !v.is_finite();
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
        if !(has(Layer::Phase) && has(Layer::Coherence) && has(Layer::Height)) {
            return Err("phase, coherence and height are required");
        }
        if has(Layer::Los) != has(Layer::Sigma) {
            return Err("displacement and its margin go together");
        }
        match self.reference {
            Some((x, y, r)) if x < self.width && y < self.height && r > 0.0 && r.is_finite() => {}
            None if !has(Layer::Los) => {}
            _ => return Err("displacement needs a reference area inside the map"),
        }
        let cells = self.width.checked_mul(self.height);
        if self.layers.iter().any(|(_, v)| Some(v.len()) != cells) {
            return Err("layer size does not match the grid");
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
        let json = format!(
            "{{\n  \"version\": 1,\n  \"id\": {},\n  \"kind\": \"{kind}\",\n  \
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_that_would_mislead_is_refused() {
        let mut s = Scene {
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
            layers: Layer::ALL.map(|l| (l, vec![0.5; 4])).to_vec(),
        };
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
    fn round_trip_stays_within_half_a_step() {
        for layer in Layer::ALL {
            let values: Vec<f32> = (0..200).map(|i| i as f32 * 0.0049).collect();
            let bytes = encode(layer, &values);
            for (i, &v) in values.iter().enumerate() {
                let got = decode(layer, &bytes, i).unwrap();
                assert!((got - f64::from(v)).abs() <= layer.scale() * 0.5 + 1e-7);
            }
        }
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
