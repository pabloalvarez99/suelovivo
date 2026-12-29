//! Radiometric calibration: digital numbers to backscatter.

use crate::{Error, Result, xml};

struct Vector {
    line: f64,
    pixels: Vec<f64>,
    sigma: Vec<f64>,
}

/// The `sigmaNought` look-up table of a calibration annotation.
pub struct Calibration {
    vectors: Vec<Vector>,
}

impl Calibration {
    pub fn parse(source: &str) -> Result<Self> {
        let root = xml::parse(source)?;
        let mut elements = Vec::new();
        root.find_all("calibrationVector", &mut elements);
        let vectors = elements
            .iter()
            .map(|e| {
                let v = Vector {
                    line: e.number("line")?,
                    pixels: e.numbers("pixel")?,
                    sigma: e.numbers("sigmaNought")?,
                };
                let increasing = v.pixels.windows(2).all(|w| w[0] < w[1]);
                if v.pixels.len() < 2 || v.pixels.len() != v.sigma.len() || !increasing {
                    return Err(Error::format("malformed calibration vector"));
                }
                Ok(v)
            })
            .collect::<Result<Vec<_>>>()?;
        if vectors.is_empty() || vectors.windows(2).any(|w| w[0].line >= w[1].line) {
            return Err(Error::format("calibration lines missing or out of order"));
        }
        Ok(Self { vectors })
    }

    /// The calibration constant `A` at an image position (line of the whole
    /// swath, not of the burst), bilinear between table entries and held at the
    /// edges. Backscatter is `|DN|² / A²`.
    pub fn sigma_nought(&self, line: f64, pixel: f64) -> f64 {
        let after = self.vectors.partition_point(|v| v.line <= line);
        let low = after.saturating_sub(1);
        let high = after.min(self.vectors.len() - 1);
        let (a, b) = (&self.vectors[low], &self.vectors[high]);
        let along = |v: &Vector| {
            let i = v
                .pixels
                .partition_point(|p| *p <= pixel)
                .clamp(1, v.pixels.len() - 1);
            let t = ((pixel - v.pixels[i - 1]) / (v.pixels[i] - v.pixels[i - 1])).clamp(0.0, 1.0);
            v.sigma[i - 1] + t * (v.sigma[i] - v.sigma[i - 1])
        };
        let t = if high == low {
            0.0
        } else {
            ((line - a.line) / (b.line - a.line)).clamp(0.0, 1.0)
        };
        along(a) + t * (along(b) - along(a))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_bilinear_and_held_at_the_edges() {
        let vector = |line: i32, a: f64| {
            format!(
                "<calibrationVector><line>{line}</line><pixel>0 10 20</pixel>\
                 <sigmaNought>{a} {} {}</sigmaNought></calibrationVector>",
                a + 10.0,
                a + 40.0
            )
        };
        let xml = format!(
            "<calibration><calibrationVectorList>{}{}</calibrationVectorList></calibration>",
            vector(0, 100.0),
            vector(100, 200.0)
        );
        let table = Calibration::parse(&xml).unwrap();
        assert_eq!(table.sigma_nought(0.0, 5.0), 105.0);
        assert_eq!(table.sigma_nought(50.0, 15.0), 175.0);
        assert_eq!(table.sigma_nought(-9.0, -9.0), 100.0);
        assert_eq!(table.sigma_nought(999.0, 999.0), 240.0);
    }
}
