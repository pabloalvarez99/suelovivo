//! Synthetic radar pairs with known truth.
//!
//! The ground is a dense cloud of random point scatterers laid on a gridded
//! terrain. Each acquisition locates every scatterer from its own orbit and
//! adds up their impulse responses, so topographic phase, range and azimuth
//! offsets and baseline decorrelation arise from the geometry instead of being
//! painted on. Deformation, atmosphere, temporal decorrelation, thermal noise
//! and a timing error are injected with known values.
//!
//! What this does not model: raw echoes and focusing, layover and shadow,
//! backscatter that varies with slope, orbit errors and Earth rotation.

pub mod copiapo;
mod geometry;
mod math;
mod model;
mod signal;
mod stack;

use suelovivo_types::{
    Dem, RadarGeometry, RangePolynomial, Raster, SPEED_OF_LIGHT, Slc, TopsBurst,
};

use crate::{
    geometry::Orbit,
    math::{Random, V3, add, cross, dot, norm, scale, sub, unit},
    model::Screen,
    signal::{REACH, Sweep, Target},
};

pub use crate::model::{Atmosphere, Deformation};
pub use crate::stack::{Acquisition, History, Stack};

/// Sentinel-1 IW1 values, from a real annotation.
const RADAR_FREQUENCY: f64 = 5.405_000_454_334_35e9;
const RANGE_SAMPLING: f64 = 64.345_238_125_714_28e6;
const RANGE_BANDWIDTH: f64 = 56.5e6;
const AZIMUTH_BANDWIDTH: f64 = 327.0;
const LINE_INTERVAL: f64 = 2.055_556_299_999_998e-3;
const STEERING_DEG: f64 = 1.590_368_784;
const ALTITUDE: f64 = 702_000.0;
const SPEED: f64 = 7_590.0;

/// A Gaussian hill, metres east and north of the scene centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hill {
    pub east: f64,
    pub north: f64,
    pub radius: f64,
    pub height: f64,
}

/// Everything that determines a synthetic pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    /// Scene centre, degrees.
    pub latitude: f64,
    pub longitude: f64,
    /// Ground track azimuth, degrees east of north.
    pub heading: f64,
    /// Degrees from vertical at the scene centre.
    pub incidence: f64,
    /// Ellipsoidal height of the terrain away from hills, m.
    pub base_height: f64,
    pub hills: Vec<Hill>,
    /// Real relief, ellipsoidal metres, instead of `base_height` and `hills`.
    /// It has to cover [`Scene::footprint`].
    pub terrain: Option<Dem>,

    pub bursts: usize,
    /// Size of each burst image.
    pub lines: usize,
    pub samples: usize,
    /// Rows shared by consecutive bursts.
    pub overlap: usize,
    /// Azimuth steering on; off gives a stripmap-like pair.
    pub tops: bool,

    /// Distance between the orbits across the line of sight, m.
    pub perpendicular_baseline: f64,
    /// How much later the second image starts and how much farther its first
    /// column is, in (fractional) pixels. Declared correctly in its metadata.
    pub grid_shift: (f64, f64),
    /// Lines by which the second image's metadata misstates its start time:
    /// the error that enhanced spectral diversity has to find.
    pub timing_error: f64,

    pub deformation: Vec<Deformation>,
    pub atmosphere: Option<Atmosphere>,
    /// Coherence left by changes of the surface, 0 to 1.
    pub temporal_coherence: f64,
    /// Thermal signal to noise ratio, dB. `None` means no noise.
    pub snr_db: Option<f64>,
    /// Scatterers per pixel.
    pub density: f64,
    pub seed: u64,
    pub threads: usize,
}

impl Default for Scene {
    /// A small descending scene in the Atacama with a subsiding bowl.
    fn default() -> Self {
        Self {
            latitude: -27.45,
            longitude: -70.30,
            heading: -167.0,
            incidence: 34.0,
            base_height: 400.0,
            hills: vec![
                Hill {
                    east: -900.0,
                    north: 300.0,
                    radius: 600.0,
                    height: 180.0,
                },
                Hill {
                    east: 1100.0,
                    north: -500.0,
                    radius: 800.0,
                    height: 250.0,
                },
            ],
            terrain: None,
            bursts: 1,
            lines: 256,
            samples: 768,
            overlap: 64,
            tops: true,
            perpendicular_baseline: 80.0,
            grid_shift: (2.3, -3.7),
            timing_error: 0.0,
            deformation: vec![Deformation::Gaussian {
                east: 0.0,
                north: 0.0,
                radius: 500.0,
                peak: [0.0, 0.0, -0.04],
            }],
            atmosphere: None,
            temporal_coherence: 0.9,
            snr_db: Some(15.0),
            density: 1.5,
            seed: 1,
            threads: default_threads(),
        }
    }
}

fn default_threads() -> usize {
    if cfg!(target_arch = "wasm32") {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(4))
    }
}

/// What the processing chain should recover, on a reference burst's grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Truth {
    /// Degrees and ellipsoidal metres of the ground seen by each pixel.
    pub latitude: Raster<f64>,
    pub longitude: Raster<f64>,
    pub height: Raster<f32>,
    /// Unit vector from the ground to the satellite, east/north/up.
    pub line_of_sight: Raster<[f32; 3]>,
    /// Displacement towards the satellite, m.
    pub displacement: Raster<f32>,
    /// Unwrapped interferometric phase (`reference · conj(secondary)`), rad,
    /// split by cause: `4π/λ` times the growth of the range from each.
    /// `geometric` includes flat Earth and topography.
    pub geometric_phase: Raster<f64>,
    pub deformation_phase: Raster<f32>,
    pub atmosphere_phase: Raster<f32>,
    /// Position of the same ground in the secondary image minus position in the
    /// reference, rows and columns.
    pub line_offset: Raster<f32>,
    pub sample_offset: Raster<f32>,
    /// Coherence a large window would measure.
    pub coherence: f32,
}

/// A synthetic pair, one entry per burst.
#[derive(Clone, Debug)]
pub struct Pair {
    pub reference: Vec<Slc>,
    pub secondary: Vec<Slc>,
    pub dem: Dem,
    pub truth: Vec<Truth>,
}

/// Runs `work(row, pixels_of_that_row)` for every row, split over threads in
/// fixed blocks: the result does not depend on how many.
pub(crate) fn parallel_rows<T: Send>(
    data: &mut [T],
    width: usize,
    threads: usize,
    work: impl Fn(usize, &mut [T]) + Sync,
) {
    let rows = data.len() / width;
    let block = rows.div_ceil(threads.max(1)).max(1);
    let run = |first: usize, chunk: &mut [T]| {
        for (i, row) in chunk.chunks_mut(width).enumerate() {
            work(first + i, row);
        }
    };
    if threads <= 1 {
        run(0, data);
        return;
    }
    std::thread::scope(|scope| {
        for (n, chunk) in data.chunks_mut(block * width).enumerate() {
            let run = &run;
            scope.spawn(move || run(n * block, chunk));
        }
    });
}

#[derive(Clone, Copy)]
struct Layout {
    orbit: Orbit,
    second_orbit: Orbit,
    /// Zero-Doppler time and slant range of the scene centre.
    time: f64,
    range: f64,
    spacing: f64,
    wavelength: f64,
    look_angle: f64,
    /// Unit vector across the track and the line of sight.
    across: V3,
}

impl Layout {
    fn orbit_across(&self, metres: f64) -> Orbit {
        Orbit {
            offset: scale(self.across, metres),
            ..self.orbit
        }
    }
}

impl Scene {
    fn centre_height(&self) -> f64 {
        self.terrain.as_ref().map_or(self.base_height, |d| {
            geometry::height(d, self.latitude, self.longitude)
        })
    }

    /// `(north, west, south, east)` in degrees of the ground the images can
    /// see, for terrain within `relief` metres of `base_height`. Load a model
    /// of this area to set [`Scene::terrain`].
    #[must_use]
    pub fn footprint(&self, relief: f64) -> (f64, f64, f64, f64) {
        let level = Scene {
            terrain: None,
            ..self.clone()
        };
        let l = level.layout();
        let (mut north, mut west, mut south, mut east) =
            level.corners(&l, &level.flat(), 2.0 * REACH as f64);
        let margin = 0.01 + relief.abs() * 2.0 / 111_000.0;
        (north, south) = (north + margin, south - margin);
        (west, east) = (west - margin, east + margin);
        (north, west, south, east)
    }

    /// Level ground at `base_height`, everywhere.
    fn flat(&self) -> Dem {
        Dem {
            north: 90.0,
            west: -180.0,
            lat_step: 180.0,
            lon_step: 360.0,
            height: Raster {
                width: 2,
                height: 2,
                data: vec![self.base_height as f32; 4],
            },
        }
    }

    /// `(north, west, south, east)` of the image corners, `extra` pixels out.
    fn corners(&self, l: &Layout, dem: &Dem, extra: f64) -> (f64, f64, f64, f64) {
        let first = self.burst(l, 0);
        let last = self.burst(l, self.bursts - 1);
        let times = [
            first.first_line_time - extra * LINE_INTERVAL,
            last.first_line_time + (self.lines as f64 + extra) * LINE_INTERVAL,
        ];
        let ranges = [
            first.near_range - extra * l.spacing,
            first.near_range + (self.samples as f64 + extra) * l.spacing,
        ];
        let (mut south, mut north, mut west, mut east) = (90.0f64, -90.0f64, 180.0f64, -180.0f64);
        for t in times {
            for r in ranges {
                let (p, _) = l.orbit.ground(t, r, dem, l.look_angle);
                let (lat, lon, _) = math::to_geodetic(p);
                (south, north) = (south.min(lat), north.max(lat));
                (west, east) = (west.min(lon), east.max(lon));
            }
        }
        (north, west, south, east)
    }

    fn layout(&self) -> Layout {
        let [east, north, _] = math::enu(self.latitude, self.longitude);
        let target = math::to_ecef(self.latitude, self.longitude, self.centre_height());
        let earth = norm(target);
        let radial = unit(target);
        let heading = self.heading.to_radians();
        let along = add(
            scale(north, libm::cos(heading)),
            scale(east, libm::sin(heading)),
        );
        let along = unit(sub(along, scale(radial, dot(along, radial))));
        let right = unit(cross(along, radial));
        let orbit_radius = earth + ALTITUDE;
        let incidence = self.incidence.to_radians();
        let off_nadir = libm::asin(earth * libm::sin(incidence) / orbit_radius);
        let central = incidence - off_nadir;
        let up = add(
            scale(radial, libm::cos(central)),
            scale(right, -libm::sin(central)),
        );
        let time = 50_000_000.0;
        let mut orbit = Orbit {
            up,
            along,
            radius: orbit_radius,
            rate: SPEED / orbit_radius,
            epoch: time,
            offset: [0.0; 3],
        };
        let position = orbit.state(time).position;
        let look = unit(sub(target, position));
        let across = unit(cross(along, look));
        let range = norm(sub(target, position));
        orbit.epoch = time;
        let second_orbit = Orbit {
            offset: scale(across, self.perpendicular_baseline),
            ..orbit
        };
        Layout {
            across,
            orbit,
            second_orbit,
            time,
            range,
            spacing: SPEED_OF_LIGHT / (2.0 * RANGE_SAMPLING),
            wavelength: SPEED_OF_LIGHT / RADAR_FREQUENCY,
            look_angle: off_nadir,
        }
    }

    /// Image geometry of burst `index`, true values.
    fn burst(&self, l: &Layout, index: usize) -> RadarGeometry {
        let step = self.lines.saturating_sub(self.overlap) as f64;
        let middle =
            l.time + (index as f64 - (self.bursts - 1) as f64 / 2.0) * step * LINE_INTERVAL;
        let first = middle - (self.lines - 1) as f64 / 2.0 * LINE_INTERVAL;
        RadarGeometry {
            wavelength: l.wavelength,
            near_range: l.range - (self.samples - 1) as f64 / 2.0 * l.spacing,
            range_spacing: l.spacing,
            first_line_time: first,
            line_interval: LINE_INTERVAL,
            orbit: Vec::new(),
        }
    }

    fn tops(&self, g: &RadarGeometry, mid_range: f64) -> TopsBurst {
        let tau0 = 2.0 * g.near_range / SPEED_OF_LIGHT;
        TopsBurst {
            steering_rate: STEERING_DEG.to_radians(),
            fm_rate: RangePolynomial {
                tau0,
                c: [-2_320.266_6, 450_135.2, -7.918_6e7],
            },
            doppler_centroid: RangePolynomial {
                tau0,
                c: [-1.793_6, 3_565.0, -3.326e6],
            },
            mid_time: g.first_line_time + (self.lines - 1) as f64 / 2.0 * g.line_interval,
            mid_range_time: 2.0 * mid_range / SPEED_OF_LIGHT,
        }
    }

    fn sweep(&self, g: &RadarGeometry, tops: TopsBurst) -> Option<Sweep> {
        self.tops.then(|| Sweep {
            tops,
            steering_doppler_rate: 2.0 * SPEED / g.wavelength * tops.steering_rate,
            near_tau: 2.0 * g.near_range / SPEED_OF_LIGHT,
            tau_step: 2.0 * g.range_spacing / SPEED_OF_LIGHT,
            line_interval: g.line_interval,
            middle_line: (self.lines - 1) as f64 / 2.0,
        })
    }

    fn terrain(&self, l: &Layout) -> Dem {
        const STEP: f64 = 1.0 / 3600.0;
        if let Some(dem) = &self.terrain {
            let (north, west, south, east) = self.corners(l, dem, 2.0 * REACH as f64);
            let bottom = dem.north - (dem.height.height - 1) as f64 * dem.lat_step;
            let right = dem.west + (dem.height.width - 1) as f64 * dem.lon_step;
            assert!(
                north <= dem.north && south >= bottom && west >= dem.west && east <= right,
                "the terrain does not cover the scene: {north} {west} {south} {east}"
            );
            return dem.clone();
        }
        let (mut north, mut west, mut south, mut east) = self.corners(l, &self.flat(), 0.0);
        // Margin for hills, which move points in range, and for the baseline.
        let tallest: f64 = self.hills.iter().map(|h| h.height.abs()).sum();
        let margin = 0.01 + tallest * 2.0 / 111_000.0;
        (south, north, west, east) = (south - margin, north + margin, west - margin, east + margin);
        let width = ((east - west) / STEP).ceil() as usize + 1;
        let height = ((north - south) / STEP).ceil() as usize + 1;
        let mut grid = Raster::<f32>::new(width, height);
        parallel_rows(&mut grid.data, width, self.threads, |i, row| {
            for (j, cell) in row.iter_mut().enumerate() {
                let (e, n) = self.local(north - i as f64 * STEP, west + j as f64 * STEP);
                let hills: f64 = self
                    .hills
                    .iter()
                    .map(|h| {
                        let r2 = (e - h.east) * (e - h.east) + (n - h.north) * (n - h.north);
                        h.height * libm::exp(-r2 / (2.0 * h.radius * h.radius))
                    })
                    .sum();
                *cell = (self.base_height + hills) as f32;
            }
        });
        Dem {
            north,
            west,
            lat_step: STEP,
            lon_step: STEP,
            height: grid,
        }
    }

    /// Metres east and north of the scene centre.
    fn local(&self, lat: f64, lon: f64) -> (f64, f64) {
        const DEGREE: f64 = 6_371_000.0 * std::f64::consts::PI / 180.0;
        (
            (lon - self.longitude) * DEGREE * libm::cos(self.latitude.to_radians()),
            (lat - self.latitude) * DEGREE,
        )
    }

    /// Ground displacement at a position, as an ECEF vector.
    fn motion(&self, lat: f64, lon: f64) -> V3 {
        let (e, n) = self.local(lat, lon);
        let sum = self
            .deformation
            .iter()
            .fold([0.0; 3], |a, d| add(a, d.at(e, n)));
        let axes = math::enu(lat, lon);
        add(
            add(scale(axes[0], sum[0]), scale(axes[1], sum[1])),
            scale(axes[2], sum[2]),
        )
    }

    /// Builds the pair.
    ///
    /// # Panics
    ///
    /// If there are no bursts or pixels, or the overlap is a whole burst.
    pub fn generate(&self) -> Pair {
        assert!(self.bursts > 0 && self.lines > 0 && self.samples > 0 && self.density > 0.0);
        assert!(self.bursts == 1 || self.overlap < self.lines);
        let l = self.layout();
        let dem = self.terrain(&l);
        let screen = self.atmosphere.as_ref().map(|a| Screen::new(a, self.seed));
        let delay = |lat: f64, lon: f64| {
            let (e, n) = self.local(lat, lon);
            screen.as_ref().map_or(0.0, |s| s.at(e, n))
        };
        let scatterers = self.scatterers(&l, &dem, &delay);
        let coherence =
            self.expected_coherence(&l, self.temporal_coherence, self.perpendicular_baseline);

        let mut pair = Pair {
            reference: Vec::new(),
            secondary: Vec::new(),
            truth: Vec::new(),
            dem,
        };
        for burst in 0..self.bursts {
            let reference = self.burst(&l, burst);
            let mut secondary = reference.clone();
            secondary.first_line_time += self.grid_shift.0 * LINE_INTERVAL;
            secondary.near_range += self.grid_shift.1 * l.spacing;
            // Both images share the range reference of the reference swath.
            for (which, grid, orbit) in [(0, &reference, l.orbit), (1, &secondary, l.second_orbit)]
            {
                let image = self.image(
                    &l,
                    (grid, orbit),
                    scatterers.iter().map(|s| s.seen[which]),
                    10 + (burst * 2 + which) as u64,
                    if which == 1 { self.timing_error } else { 0.0 },
                );
                if which == 0 {
                    pair.reference.push(image);
                } else {
                    pair.secondary.push(image);
                }
            }
            let grids = (&reference, &secondary);
            pair.truth
                .push(self.truth(&l, &pair.dem, &delay, grids, 1.0, coherence));
        }
        pair
    }

    /// One burst as seen from `orbit` on `grid`: azimuth time, slant range and
    /// amplitude of every scatterer give the samples; the metadata states a
    /// start time `timing_error` lines off.
    fn image(
        &self,
        l: &Layout,
        (grid, orbit): (&RadarGeometry, Orbit),
        seen: impl Iterator<Item = (f64, f64, (f64, f64))>,
        stream: u64,
        timing_error: f64,
    ) -> Slc {
        let noise_power = self.snr_db.map_or(0.0, |db| {
            self.density
                * signal::response_energy(AZIMUTH_BANDWIDTH * LINE_INTERVAL)
                * signal::response_energy(RANGE_BANDWIDTH / RANGE_SAMPLING)
                / libm::pow(10.0, db / 10.0)
        });
        let tops = self.tops(grid, l.range);
        let reach = REACH as f64;
        let mut targets: Vec<Target> = seen
            .filter_map(|(time, range, a)| {
                let line = (time - grid.first_line_time) / grid.line_interval;
                let sample = (range - grid.near_range) / grid.range_spacing;
                // A burst only hears what its own beam swept: scatterers
                // beyond its edges do not leak in.
                let inside = line > -reach
                    && line < self.lines as f64 + reach
                    && sample > -reach
                    && sample < self.samples as f64 + reach;
                inside.then_some(Target {
                    line,
                    sample,
                    re: a.0,
                    im: a.1,
                })
            })
            .collect();
        let samples = signal::focus(
            &mut targets,
            self.samples,
            self.lines,
            (
                AZIMUTH_BANDWIDTH * LINE_INTERVAL,
                RANGE_BANDWIDTH / RANGE_SAMPLING,
            ),
            self.sweep(grid, tops),
            noise_power,
            (self.seed, stream),
            self.threads,
        );
        let mut geometry = grid.clone();
        geometry.first_line_time += timing_error * LINE_INTERVAL;
        // The declared middle of the burst follows the declared start.
        let mut tops = tops;
        tops.mid_time += geometry.first_line_time - grid.first_line_time;
        geometry.orbit = (-6..=6)
            .map(|k| orbit.state(l.time + 10.0 * f64::from(k)))
            .collect();
        Slc {
            samples,
            geometry,
            tops: self.tops.then_some(tops),
        }
    }

    /// Temporal, thermal and baseline decorrelation of distributed scatterers.
    fn expected_coherence(&self, l: &Layout, temporal: f64, baseline: f64) -> f32 {
        let thermal = self.snr_db.map_or(1.0, |db| {
            let snr = libm::pow(10.0, db / 10.0);
            snr / (1.0 + snr)
        });
        // Spectral shift between the two views of flat ground.
        let shift =
            RADAR_FREQUENCY * baseline.abs() / (l.range * libm::tan(self.incidence.to_radians()));
        let spatial = (1.0 - shift / RANGE_BANDWIDTH).max(0.0);
        (temporal * thermal * spatial) as f32
    }

    fn lattice(&self, l: &Layout, widest_baseline: f64) -> Lattice {
        let first = self.burst(l, 0);
        let last = self.burst(l, self.bursts - 1);
        // A lattice over the whole swath, jittered inside each cell, so that
        // overlapping bursts see the same ground.
        let cell = 1.0 / libm::sqrt(self.density);
        let margin = 2.0 * REACH as f64
            + self.grid_shift.0.abs().max(self.grid_shift.1.abs())
            + widest_baseline.abs() / 10.0;
        let span = (last.first_line_time - first.first_line_time) / LINE_INTERVAL;
        Lattice {
            rows: ((span + self.lines as f64 + 2.0 * margin) / cell).ceil() as usize,
            columns: ((self.samples as f64 + 2.0 * margin) / cell).ceil() as usize,
            cell,
            margin,
            first_time: first.first_line_time,
            near_range: first.near_range,
            spacing: l.spacing,
        }
    }

    fn scatterers(
        &self,
        l: &Layout,
        dem: &Dem,
        delay: &(impl Fn(f64, f64) -> f64 + Sync),
    ) -> Vec<Scatterer> {
        let lattice = self.lattice(l, self.perpendicular_baseline);
        let Lattice { rows, columns, .. } = lattice;
        let empty = Scatterer {
            seen: [(0.0, 0.0, (0.0, 0.0)); 2],
        };
        let mut all = vec![empty; rows * columns];
        let keep = self.temporal_coherence.clamp(0.0, 1.0);
        let change = libm::sqrt(1.0 - keep * keep);
        let k = 4.0 * std::f64::consts::PI / l.wavelength;
        parallel_rows(&mut all, columns, self.threads, |i, row| {
            let mut angle = l.look_angle;
            for (j, out) in row.iter_mut().enumerate() {
                let mut r = Random::new(self.seed, 1, (i * columns + j) as u64);
                let (time, range) = lattice.place(&mut r, i, j);
                let (ground, converged) = l.orbit.ground(time, range, dem, angle);
                angle = converged;
                let (lat, lon, _) = math::to_geodetic(ground);
                let moved = add(ground, self.motion(lat, lon));
                let (time2, range2) = l.second_orbit.zero_doppler(moved, time);
                let a = r.complex_gaussian();
                let b = r.complex_gaussian();
                let a2 = (keep * a.0 + change * b.0, keep * a.1 + change * b.1);
                // Phase of the two-way path; the second pass also crosses the
                // extra water vapour.
                let turn = |a: (f64, f64), path: f64| {
                    let phase = -k * path;
                    let (s, c) = (libm::sin(phase), libm::cos(phase));
                    (a.0 * c - a.1 * s, a.0 * s + a.1 * c)
                };
                out.seen = [
                    (time, range, turn(a, range)),
                    (time2, range2, turn(a2, range2 + delay(lat, lon))),
                ];
            }
        });
        all
    }

    fn truth(
        &self,
        l: &Layout,
        dem: &Dem,
        delay: &(impl Fn(f64, f64) -> f64 + Sync),
        (reference, secondary): (&RadarGeometry, &RadarGeometry),
        progress: f64,
        coherence: f32,
    ) -> Truth {
        #[derive(Clone, Copy, Default)]
        struct Pixel {
            lat: f64,
            lon: f64,
            height: f32,
            sight: [f32; 3],
            displacement: f32,
            geometric: f64,
            deformation: f32,
            atmosphere: f32,
            line: f32,
            sample: f32,
        }
        let width = self.samples;
        let k = 4.0 * std::f64::consts::PI / l.wavelength;
        let mut pixels = vec![Pixel::default(); width * self.lines];
        parallel_rows(&mut pixels, width, self.threads, |i, row| {
            let time = reference.first_line_time + i as f64 * LINE_INTERVAL;
            let mut angle = l.look_angle;
            for (j, out) in row.iter_mut().enumerate() {
                let range = reference.near_range + j as f64 * l.spacing;
                let (ground, converged) = l.orbit.ground(time, range, dem, angle);
                angle = converged;
                let (lat, lon, height) = math::to_geodetic(ground);
                let (_, still) = l.second_orbit.zero_doppler(ground, time);
                let moved = add(ground, scale(self.motion(lat, lon), progress));
                let (time2, range2) = l.second_orbit.zero_doppler(moved, time);
                let look = unit(sub(l.orbit.state(time).position, ground));
                let axes = math::enu(lat, lon);
                *out = Pixel {
                    lat,
                    lon,
                    height: height as f32,
                    sight: axes.map(|a| dot(look, a) as f32),
                    displacement: (still - range2) as f32,
                    geometric: k * (still - range),
                    deformation: (k * (range2 - still)) as f32,
                    atmosphere: (k * delay(lat, lon)) as f32,
                    line: ((time2 - secondary.first_line_time) / LINE_INTERVAL - i as f64) as f32,
                    sample: ((range2 - secondary.near_range) / l.spacing - j as f64) as f32,
                };
            }
        });
        fn layer<T>(pixels: &[Pixel], width: usize, f: impl Fn(&Pixel) -> T) -> Raster<T> {
            Raster {
                width,
                height: pixels.len() / width,
                data: pixels.iter().map(f).collect(),
            }
        }
        Truth {
            latitude: layer(&pixels, width, |p| p.lat),
            longitude: layer(&pixels, width, |p| p.lon),
            height: layer(&pixels, width, |p| p.height),
            line_of_sight: layer(&pixels, width, |p| p.sight),
            displacement: layer(&pixels, width, |p| p.displacement),
            geometric_phase: layer(&pixels, width, |p| p.geometric),
            deformation_phase: layer(&pixels, width, |p| p.deformation),
            atmosphere_phase: layer(&pixels, width, |p| p.atmosphere),
            line_offset: layer(&pixels, width, |p| p.line),
            sample_offset: layer(&pixels, width, |p| p.sample),
            coherence,
        }
    }
}

/// Azimuth time, slant range and complex amplitude in each acquisition.
#[derive(Clone, Copy)]
struct Scatterer {
    seen: [(f64, f64, (f64, f64)); 2],
}

/// Jittered grid of scatterer positions in radar coordinates.
#[derive(Clone, Copy)]
struct Lattice {
    rows: usize,
    columns: usize,
    cell: f64,
    margin: f64,
    first_time: f64,
    near_range: f64,
    spacing: f64,
}

impl Lattice {
    /// Azimuth time and slant range of the scatterer of cell (`i`, `j`).
    fn place(&self, r: &mut Random, i: usize, j: usize) -> (f64, f64) {
        let line = (i as f64 + r.uniform()) * self.cell - self.margin;
        let sample = (j as f64 + r.uniform()) * self.cell - self.margin;
        (
            self.first_time + line * LINE_INTERVAL,
            self.near_range + sample * self.spacing,
        )
    }
}
