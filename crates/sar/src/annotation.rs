//! The product annotation of a Sentinel-1 SLC: timing, Doppler and orbit.
//!
//! Field meanings follow ESA's "Sentinel-1 Product Specification". The file may
//! be the annotation from a SAFE product (`<product>`) or a wrapper that embeds
//! it, such as the burst metadata served by ASF.

use suelovivo_types::{RadarGeometry, RangePolynomial, SPEED_OF_LIGHT, StateVector, TopsBurst};

use crate::{
    Error, Result, orbit,
    time::parse_utc,
    xml::{self, Element},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Burst {
    /// Zero-Doppler time of the first line, s.
    pub azimuth_time: f64,
    /// First and last valid column of each line; `-1` marks an empty line.
    pub first_valid: Vec<i32>,
    pub last_valid: Vec<i32>,
}

/// A point of ESA's own geolocation grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridPoint {
    pub azimuth_time: f64,
    /// Two-way slant range time, s.
    pub range_time: f64,
    pub line: i64,
    pub pixel: i64,
    pub latitude: f64,
    pub longitude: f64,
    /// Above the ellipsoid, m.
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    /// `IW1`, `IW2`, `IW3`, ...
    pub swath: String,
    pub polarisation: String,
    /// Hz.
    pub radar_frequency: f64,
    /// Hz.
    pub range_sampling_rate: f64,
    /// rad/s.
    pub steering_rate: f64,
    /// Two-way range time of column 0, s.
    pub slant_range_time: f64,
    /// s.
    pub line_interval: f64,
    pub lines_per_burst: usize,
    pub samples_per_burst: usize,
    pub bursts: Vec<Burst>,
    /// Azimuth time of each estimate and its polynomial.
    pub fm_rates: Vec<(f64, RangePolynomial)>,
    pub doppler_centroids: Vec<(f64, RangePolynomial)>,
    pub orbit: Vec<StateVector>,
    pub grid: Vec<GridPoint>,
}

impl Annotation {
    /// Parses the first swath found in the document.
    pub fn parse(source: &str) -> Result<Self> {
        Self::parse_swath(source, None)
    }

    /// Parses the annotation of `swath` and `polarisation`, for documents that
    /// embed several.
    pub fn parse_swath(source: &str, wanted: Option<(&str, &str)>) -> Result<Self> {
        let root = xml::parse(source)?;
        let mut candidates = Vec::new();
        products(&root, &mut candidates);
        for product in candidates {
            let header = product.path("adsHeader")?;
            let swath = &header.path("swath")?.text;
            let polarisation = &header.path("polarisation")?.text;
            if wanted.is_none_or(|(s, p)| s == swath && p == polarisation) {
                return Self::from_element(product, swath, polarisation);
            }
        }
        Err(Error::format("no matching SLC annotation in the document"))
    }

    fn from_element(root: &Element, swath: &str, polarisation: &str) -> Result<Self> {
        let product = root.path("generalAnnotation/productInformation")?;
        let image = root.path("imageAnnotation/imageInformation")?;
        let timing = root.path("swathTiming")?;

        let bursts = list(timing, "burstList", "burst")?
            .map(|b| {
                Ok(Burst {
                    azimuth_time: utc(b, "azimuthTime")?,
                    first_valid: b.numbers("firstValidSample")?,
                    last_valid: b.numbers("lastValidSample")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        let general = root.path("generalAnnotation")?;
        let fm_rates = list(general, "azimuthFmRateList", "azimuthFmRate")?
            .map(|e| {
                // Older processors wrote three separate coefficients.
                let c = if e.child("azimuthFmRatePolynomial").is_some() {
                    coefficients(e, "azimuthFmRatePolynomial")?
                } else {
                    [e.number("c0")?, e.number("c1")?, e.number("c2")?]
                };
                let tau0 = e.number("t0")?;
                Ok((utc(e, "azimuthTime")?, RangePolynomial { tau0, c }))
            })
            .collect::<Result<Vec<_>>>()?;

        let doppler = root.path("dopplerCentroid")?;
        let doppler_centroids = list(doppler, "dcEstimateList", "dcEstimate")?
            .map(|e| {
                let c = coefficients(e, "dataDcPolynomial")?;
                let tau0 = e.number("t0")?;
                Ok((utc(e, "azimuthTime")?, RangePolynomial { tau0, c }))
            })
            .collect::<Result<Vec<_>>>()?;

        let orbit = list(general, "orbitList", "orbit")?
            .map(|o| {
                let xyz = |part: &str| -> Result<[f64; 3]> {
                    let p = o.path(part)?;
                    Ok([p.number("x")?, p.number("y")?, p.number("z")?])
                };
                Ok(StateVector {
                    time: utc(o, "time")?,
                    position: xyz("position")?,
                    velocity: xyz("velocity")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        orbit::check(&orbit)?;

        let grid = match root.child("geolocationGrid") {
            None => Vec::new(),
            Some(g) => list(g, "geolocationGridPointList", "geolocationGridPoint")?
                .map(|p| {
                    Ok(GridPoint {
                        azimuth_time: utc(p, "azimuthTime")?,
                        range_time: p.number("slantRangeTime")?,
                        line: p.number("line")?,
                        pixel: p.number("pixel")?,
                        latitude: p.number("latitude")?,
                        longitude: p.number("longitude")?,
                        height: p.number("height")?,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
        };

        let parsed = Self {
            swath: swath.to_owned(),
            polarisation: polarisation.to_owned(),
            radar_frequency: product.number("radarFrequency")?,
            range_sampling_rate: product.number("rangeSamplingRate")?,
            steering_rate: product.number::<f64>("azimuthSteeringRate")?.to_radians(),
            slant_range_time: image.number("slantRangeTime")?,
            line_interval: image.number("azimuthTimeInterval")?,
            lines_per_burst: timing.number("linesPerBurst")?,
            samples_per_burst: timing.number("samplesPerBurst")?,
            bursts,
            fm_rates,
            doppler_centroids,
            orbit,
            grid,
        };
        let positive = [
            parsed.radar_frequency,
            parsed.range_sampling_rate,
            parsed.line_interval,
            parsed.slant_range_time,
        ];
        if positive.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err(Error::format("timing values must be positive"));
        }
        Ok(parsed)
    }

    /// Geometry and TOPS parameters of burst `index` (counted from zero; ASF
    /// URLs count the same way).
    pub fn burst(&self, index: usize) -> Result<(RadarGeometry, TopsBurst)> {
        let burst = self
            .bursts
            .get(index)
            .ok_or_else(|| Error::format(format!("burst {index} of {}", self.bursts.len())))?;
        let middle =
            burst.azimuth_time + 0.5 * self.line_interval * (self.lines_per_burst as f64 - 1.0);
        let nearest = |estimates: &[(f64, RangePolynomial)]| {
            estimates
                .iter()
                .min_by(|a, b| (a.0 - middle).abs().total_cmp(&(b.0 - middle).abs()))
                .map(|e| e.1)
                .ok_or_else(|| Error::format("no Doppler or FM rate estimates"))
        };
        let geometry = RadarGeometry {
            wavelength: SPEED_OF_LIGHT / self.radar_frequency,
            near_range: self.slant_range_time * SPEED_OF_LIGHT / 2.0,
            range_spacing: SPEED_OF_LIGHT / (2.0 * self.range_sampling_rate),
            first_line_time: burst.azimuth_time,
            line_interval: self.line_interval,
            orbit: self.orbit.clone(),
        };
        let tops = TopsBurst {
            steering_rate: self.steering_rate,
            fm_rate: nearest(&self.fm_rates)?,
            doppler_centroid: nearest(&self.doppler_centroids)?,
            mid_time: middle,
            mid_range_time: self.slant_range_time
                + 0.5 * (self.samples_per_burst as f64 - 1.0) / self.range_sampling_rate,
        };
        Ok((geometry, tops))
    }
}

/// Elements that look like an SLC product annotation, wherever they are nested.
fn products<'a>(e: &'a Element, out: &mut Vec<&'a Element>) {
    if e.child("swathTiming").is_some() && e.child("adsHeader").is_some() {
        out.push(e);
        return;
    }
    for c in &e.children {
        products(c, out);
    }
}

fn list<'a>(
    parent: &'a Element,
    list: &str,
    item: &'a str,
) -> Result<impl Iterator<Item = &'a Element>> {
    Ok(parent
        .path(list)?
        .children
        .iter()
        .filter(move |c| c.name == item))
}

fn utc(e: &Element, name: &str) -> Result<f64> {
    parse_utc(&e.path(name)?.text)
}

fn coefficients(e: &Element, name: &str) -> Result<[f64; 3]> {
    e.numbers::<f64>(name)?
        .try_into()
        .map_err(|_| Error::format(format!("<{name}> needs three coefficients")))
}
