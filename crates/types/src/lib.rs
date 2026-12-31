//! Plain data shared by the crates: what a radar image is and how it was taken.
//!
//! Units are SI. Rasters are row-major, one row per azimuth line, one column per
//! range sample. Times are seconds from a common epoch chosen by the producer;
//! both images of a pair and their orbits use the same epoch.

/// Fewest dates a history needs to have a rate: one more than the terms of the
/// fit. Here so that the fit, the writer of scenes and the map read one number.
pub const MIN_RATE_DATES: usize = 5;

/// Speed of light in vacuum, m/s.
pub const SPEED_OF_LIGHT: f64 = 299_792_458.0;

/// A single-precision complex sample.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct Complex32 {
    pub re: f32,
    pub im: f32,
}

impl Complex32 {
    pub const fn new(re: f32, im: f32) -> Self {
        Self { re, im }
    }
}

/// A dense two-dimensional array, row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster<T> {
    pub width: usize,
    pub height: usize,
    pub data: Vec<T>,
}

impl<T: Clone + Default> Raster<T> {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            data: vec![T::default(); width * height],
        }
    }
}

impl<T> Raster<T> {
    pub fn row(&self, line: usize) -> &[T] {
        &self.data[line * self.width..(line + 1) * self.width]
    }
}

/// Satellite position and velocity in Earth-fixed WGS84 coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StateVector {
    pub time: f64,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

/// Timing of a right-looking radar image in zero-Doppler coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct RadarGeometry {
    /// Carrier wavelength, m.
    pub wavelength: f64,
    /// Slant range of column 0, m.
    pub near_range: f64,
    /// Slant range between columns, m.
    pub range_spacing: f64,
    /// Azimuth time of row 0, s.
    pub first_line_time: f64,
    /// Time between rows, s.
    pub line_interval: f64,
    /// State vectors in increasing time, covering the image with margin.
    pub orbit: Vec<StateVector>,
}

/// A polynomial in two-way range time: `sum c[i] * (tau - tau0)^i`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RangePolynomial {
    pub tau0: f64,
    pub c: [f64; 3],
}

impl RangePolynomial {
    pub fn at(&self, tau: f64) -> f64 {
        let x = tau - self.tau0;
        self.c[0] + x * (self.c[1] + x * self.c[2])
    }
}

/// What a TOPS burst needs, beyond its geometry, to remove the azimuth ramp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopsBurst {
    /// Antenna steering rate, rad/s (the annotation gives degrees/s).
    pub steering_rate: f64,
    /// Azimuth FM rate, Hz/s.
    pub fm_rate: RangePolynomial,
    /// Doppler centroid, Hz.
    pub doppler_centroid: RangePolynomial,
    /// Azimuth time of the middle of the whole burst, s. A crop keeps the
    /// burst's value.
    pub mid_time: f64,
    /// Two-way range time of the reference column of the swath, s.
    pub mid_range_time: f64,
}

/// A focused single-look complex image.
#[derive(Clone, Debug, PartialEq)]
pub struct Slc {
    pub samples: Raster<Complex32>,
    pub geometry: RadarGeometry,
    /// `None` for stripmap-like images, which have no azimuth ramp.
    pub tops: Option<TopsBurst>,
}

/// Terrain heights on a regular latitude/longitude grid.
///
/// Heights are above the WGS84 ellipsoid, not above the geoid: a producer that
/// reads a geoid-referenced model (Copernicus DEM uses EGM2008) converts first.
/// Row 0 is the northernmost.
#[derive(Clone, Debug, PartialEq)]
pub struct Dem {
    /// Latitude and longitude of the centre of cell (0, 0), degrees.
    pub north: f64,
    pub west: f64,
    /// Cell size in degrees, both positive.
    pub lat_step: f64,
    pub lon_step: f64,
    pub height: Raster<f32>,
}
