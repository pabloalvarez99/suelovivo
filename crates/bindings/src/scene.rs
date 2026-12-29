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

/// A scene in memory, in physical units.
pub struct Scene {
    pub id: String,
    pub synthetic: bool,
    pub title_es: String,
    pub title_en: String,
    pub width: usize,
    pub height: usize,
    pub pixel_m: f64,
    pub wavelength_m: f64,
    pub los_enu: [f64; 3],
    pub attribution: Vec<String>,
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
    /// Writes `scene.json` and one file per layer. Only synthetic scenes are
    /// supported for now: observed ones also need dates and bounds.
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        let invalid = |m: &str| io::Error::new(io::ErrorKind::InvalidInput, m.to_owned());
        if !self.synthetic {
            return Err(invalid("observed scenes are not supported yet"));
        }
        fs::create_dir_all(dir)?;
        let mut layers = Vec::new();
        for (layer, values) in &self.layers {
            if values.len() != self.width * self.height {
                return Err(invalid("layer size does not match the grid"));
            }
            let file = format!("{}.{}", layer.name(), layer.dtype().name());
            fs::write(dir.join(&file), encode(*layer, values))?;
            layers.push(format!(
                "    \"{}\": {{\"file\": \"{file}\", \"dtype\": \"{}\", \"scale\": {}, \"offset\": 0}}",
                layer.name(),
                layer.dtype().name(),
                layer.scale()
            ));
        }
        let attribution: Vec<String> = self.attribution.iter().map(|a| quote(a)).collect();
        let [e, n, u] = self.los_enu;
        let json = format!(
            "{{\n  \"version\": 1,\n  \"id\": {},\n  \"kind\": \"synthetic\",\n  \
             \"title\": {{\"es\": {}, \"en\": {}}},\n  \"width\": {}, \"height\": {},\n  \
             \"pixel_m\": {},\n  \"bounds\": null,\n  \"wavelength_m\": {},\n  \
             \"dates\": [],\n  \"los_enu\": [{e}, {n}, {u}],\n  \"validation\": \"none\",\n  \
             \"attribution\": [{}],\n  \"layers\": {{\n{}\n  }}\n}}\n",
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
