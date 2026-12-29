//! An invented scene for the viewer until real processing exists: a point
//! pressure source (Mogi 1958) under invented relief, with invented noise.
//! It is not any real place.

use std::f64::consts::{PI, TAU};

use crate::scene::{Layer, Scene, Source};

/// Sentinel-1 radar wavelength, metres.
pub const WAVELENGTH_M: f64 = 0.055_465_76;

/// Surface displacement `(radial, up)` of a Mogi source in an elastic half
/// space, for a volume change `dv` (m3) at `depth` (m), at distance `r` (m).
pub fn mogi(r: f64, depth: f64, dv: f64, poisson: f64) -> (f64, f64) {
    let d2 = r * r + depth * depth;
    let k = (1.0 - poisson) * dv / (PI * d2 * d2.sqrt());
    (k * r, k * depth)
}

/// Wraps an angle to (-pi, pi].
pub fn wrap(a: f64) -> f64 {
    let w = a - TAU * ((a + PI) / TAU).floor();
    if w <= -PI { w + TAU } else { w }
}

struct Rng(u64);

impl Rng {
    /// SplitMix64, uniform in [0, 1).
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let r = (-2.0 * (1.0 - self.next()).ln()).sqrt();
        r * (TAU * self.next()).cos()
    }
}

/// Smooth random field: a sum of plane waves with the given standard deviation.
struct Waves(Vec<(f64, f64, f64, f64)>);

impl Waves {
    fn new(rng: &mut Rng, octaves: &[(f64, f64)], per_octave: usize) -> Self {
        let mut waves = Vec::new();
        for &(length_m, std) in octaves {
            let amp = std * (2.0 / per_octave as f64).sqrt();
            for _ in 0..per_octave {
                let dir = TAU * rng.next();
                let k = TAU / (length_m * (0.7 + 0.6 * rng.next()));
                waves.push((k * dir.cos(), k * dir.sin(), TAU * rng.next(), amp));
            }
        }
        Waves(waves)
    }

    fn at(&self, x: f64, y: f64) -> f64 {
        self.0
            .iter()
            .map(|&(kx, ky, phase, amp)| amp * (kx * x + ky * y + phase).cos())
            .sum()
    }
}

/// Looks per pixel assumed for the phase noise.
const LOOKS: f64 = 20.0;
/// Standard deviation of the invented atmospheric delay, mm.
const ATMOSPHERE_MM: f64 = 4.0;

const SOURCE_DEPTH_M: f64 = 6_000.0;
const SOURCE_VOLUME_M3: f64 = 2.0e7;

/// Noise-free line-of-sight displacement of the demo source, mm, at metres
/// east and north of the grid centre.
fn truth_mm(x: f64, y: f64, los_enu: [f64; 3]) -> f64 {
    let r = x.hypot(y);
    let (ur, up) = mogi(r, SOURCE_DEPTH_M, SOURCE_VOLUME_M3, 0.25);
    let (east, north) = if r > 0.0 {
        (ur * x / r, ur * y / r)
    } else {
        (0.0, 0.0)
    };
    1000.0 * (east * los_enu[0] + north * los_enu[1] + up * los_enu[2])
}

/// Builds the demo scene on a square grid of `size` pixels of 100 m.
pub fn scene(size: usize, seed: u64) -> Scene {
    let pixel_m = 100.0;
    let mut rng = Rng(seed);
    let relief = Waves::new(
        &mut rng,
        &[(22_000.0, 380.0), (8_000.0, 130.0), (3_500.0, 30.0)],
        12,
    );
    let air = Waves::new(&mut rng, &[(18_000.0, ATMOSPHERE_MM)], 16);
    let patchy = Waves::new(&mut rng, &[(9_000.0, 0.12), (1_500.0, 0.05)], 10);
    // Descending Sentinel-1 pass, ground to satellite, about 39 degrees.
    let raw: [f64; 3] = [0.615, -0.131, 0.777];
    let norm = raw.iter().map(|v| v * v).sum::<f64>().sqrt();
    let los_enu = raw.map(|v| v / norm);

    let centre = size as f64 * pixel_m / 2.0;
    let n = size * size;
    let mut layers: Vec<(Layer, Vec<f32>)> = Layer::ALL
        .iter()
        .map(|&l| (l, Vec::with_capacity(n)))
        .collect();
    for row in 0..size {
        for col in 0..size {
            let x = (col as f64 + 0.5) * pixel_m - centre;
            let y = centre - (row as f64 + 0.5) * pixel_m;
            let truth = truth_mm(x, y, los_enu);
            let height = 1200.0 + relief.at(x, y);
            let coherence = (0.78 + patchy.at(x, y)).clamp(0.05, 0.98);
            let sigma_phase = ((1.0 - coherence * coherence) / (2.0 * LOOKS)).sqrt() / coherence;
            let mm_per_rad = 1000.0 * WAVELENGTH_M / (4.0 * PI);
            let noisy_mm = truth + air.at(x, y) + rng.normal() * sigma_phase * mm_per_rad;
            let sigma_mm = (sigma_phase * mm_per_rad).hypot(ATMOSPHERE_MM);
            let phase = wrap(-noisy_mm / mm_per_rad);
            for (layer, values) in &mut layers {
                values.push(match layer {
                    Layer::Phase => phase as f32,
                    Layer::Los => noisy_mm as f32,
                    Layer::Sigma => sigma_mm as f32,
                    Layer::Coherence => coherence as f32,
                    Layer::Height => height as f32,
                });
            }
        }
    }
    Scene {
        id: "synthetic-mogi".to_owned(),
        source: Source::Synthetic,
        title_es: "Ejemplo inventado: un cerro que se hincha".to_owned(),
        title_en: "Invented example: a swelling hill".to_owned(),
        width: size,
        height: size,
        pixel_m,
        wavelength_m: WAVELENGTH_M,
        los_enu,
        attribution: Vec::new(),
        layers,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Exact result: the uplifted volume of a Mogi source is 2(1 - nu) dV.
    #[test]
    fn mogi_uplift_volume_matches_the_closed_form() {
        let (depth, dv, nu) = (5_000.0, 1.0e7, 0.25);
        // Substituting r = depth * tan(t) covers the whole plane.
        let n = 20_000;
        let dt = (PI / 2.0) / f64::from(n);
        let volume: f64 = (0..n)
            .map(|i| {
                let t = (f64::from(i) + 0.5) * dt;
                let r = depth * t.tan();
                let dr = depth / (t.cos() * t.cos()) * dt;
                mogi(r, depth, dv, nu).1 * TAU * r * dr
            })
            .sum();
        assert!((volume / (2.0 * (1.0 - nu) * dv) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn wrap_stays_in_range_and_keeps_the_angle() {
        for i in -1000..1000 {
            let a = f64::from(i) * 0.037;
            let w = wrap(a);
            assert!(w > -PI && w <= PI);
            assert!(((a - w) / TAU - ((a - w) / TAU).round()).abs() < 1e-9);
        }
    }

    /// The margin the page shows (2 sigma) must hold about 95 % of the time.
    #[test]
    fn two_sigma_covers_the_truth_about_95_percent_of_the_time() {
        let (size, mut inside, mut total) = (100, 0u32, 0u32);
        for seed in 0..20 {
            let s = scene(size, seed);
            let layer = |l: Layer| &s.layers.iter().find(|(k, _)| *k == l).unwrap().1;
            let (los, sigma) = (layer(Layer::Los), layer(Layer::Sigma));
            for i in 0..size * size {
                let half = size as f64 * s.pixel_m / 2.0;
                let x = ((i % size) as f64 + 0.5) * s.pixel_m - half;
                let y = half - ((i / size) as f64 + 0.5) * s.pixel_m;
                let error = f64::from(los[i]) - truth_mm(x, y, s.los_enu);
                inside += u32::from(error.abs() <= 2.0 * f64::from(sigma[i]));
                total += 1;
            }
        }
        let coverage = f64::from(inside) / f64::from(total);
        println!("coverage {coverage:.4}");
        assert!((0.93..0.975).contains(&coverage), "coverage {coverage}");
    }

    #[test]
    fn same_seed_same_scene() {
        let (a, b) = (scene(32, 7), scene(32, 7));
        assert!(a.layers == b.layers);
        assert!(a.layers != scene(32, 8).layers);
    }
}
