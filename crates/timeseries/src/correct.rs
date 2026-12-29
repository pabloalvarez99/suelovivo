//! Removal of what is common to an interferogram and is not ground motion:
//! the delay of a stratified atmosphere, which follows the terrain, and the
//! tilt left by orbit errors.
//!
//! Both are fitted from the image itself, so motion that happens to follow the
//! terrain or to tilt across the whole scene is removed with them. A volcano
//! inflating under its own summit is the textbook case: look at the fitted
//! coefficients before trusting a corrected result there.

use crate::linear;
use suelovivo_types::Raster;

/// Which terms to fit besides the constant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Trend {
    /// Proportional to terrain height.
    pub height: bool,
    /// A plane across the image.
    pub plane: bool,
}

/// The surface that was subtracted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Value at the image centre and zero height, m.
    pub constant: f64,
    /// m per metre of height.
    pub per_metre: f64,
    /// m from the first column to the last.
    pub across: f64,
    /// m from the first row to the last.
    pub down: f64,
}

const PASSES: usize = 30;

fn median(mut v: Vec<f64>) -> Option<f64> {
    let n = v.len();
    if n == 0 {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some((v[(n - 1) / 2] + v[n / 2]) / 2.0)
}

/// Fits `trend` to the finite pixels of `displacement`, weighted by `weight`,
/// and subtracts it in place. The fit ignores what does not follow it (Tukey's
/// biweight), so a deforming patch smaller than about a third of the image does
/// not bias it. `None`, leaving the image untouched, if too few pixels remain
/// or the terms cannot be told apart (flat terrain with `height`).
pub fn remove_trend(
    displacement: &mut Raster<f32>,
    height: &Raster<f32>,
    weight: &Raster<f32>,
    trend: Trend,
) -> Option<Fit> {
    let (w, h) = (displacement.width, displacement.height);
    assert!(
        [height, weight]
            .iter()
            .all(|r| r.width == w && r.height == h),
        "rasters share a size"
    );
    // Columns and rows in −0.5..0.5, height in km: keeps the system well scaled.
    let terms = |k: usize| {
        let x = (k % w) as f64 / (w.max(2) - 1) as f64 - 0.5;
        let y = (k / w) as f64 / (h.max(2) - 1) as f64 - 0.5;
        let z = f64::from(height.data[k]) / 1000.0;
        let mut t = [1.0, 0.0, 0.0, 0.0];
        let mut n = 1;
        for (on, v) in [(trend.height, z), (trend.plane, x), (trend.plane, y)] {
            if on {
                t[n] = v;
                n += 1;
            }
        }
        (t, n)
    };
    let pixels: Vec<usize> = (0..w * h)
        .filter(|&k| {
            crate::measured(displacement.data[k]).is_finite()
                && height.data[k].is_finite()
                && weight.data[k] > 0.0
                && weight.data[k].is_finite()
        })
        .collect();
    let n = terms(0).1;
    if pixels.len() < 10 * n {
        return None;
    }
    let mut robust = vec![1.0f64; pixels.len()];
    let mut solution = vec![0.0; n];
    for _ in 0..PASSES {
        let mut normal = vec![0.0; n * n];
        let mut right = vec![0.0; n];
        for (&k, &r) in pixels.iter().zip(&robust) {
            let t = terms(k).0;
            let q = f64::from(weight.data[k]) * r;
            for i in 0..n {
                right[i] += q * t[i] * f64::from(displacement.data[k]);
                for j in 0..n {
                    normal[i * n + j] += q * t[i] * t[j];
                }
            }
        }
        solution = linear::solve_positive(normal, right)?;
        let residuals: Vec<f64> = pixels
            .iter()
            .map(|&k| {
                let t = terms(k).0;
                let model: f64 = (0..n).map(|i| t[i] * solution[i]).sum();
                f64::from(displacement.data[k]) - model
            })
            .collect();
        // Robust standard deviation; the floor keeps exact data from dividing
        // by zero.
        let scale = 1.4826 * median(residuals.iter().map(|r| r.abs()).collect())?;
        let cut = (4.685 * scale).max(1e-6);
        for (w, r) in robust.iter_mut().zip(&residuals) {
            let u = r / cut;
            *w = if u.abs() < 1.0 {
                (1.0 - u * u).powi(2)
            } else {
                0.0
            };
        }
    }
    for (k, v) in displacement.data.iter_mut().enumerate() {
        let t = terms(k).0;
        let model: f64 = (0..n).map(|i| t[i] * solution[i]).sum();
        *v = crate::kept(crate::measured(*v) - model as f32);
    }
    let mut rest = solution[1..].iter();
    let mut take = |on: bool| {
        if on {
            *rest.next().unwrap_or(&0.0)
        } else {
            0.0
        }
    };
    let per_metre = take(trend.height) / 1000.0;
    Some(Fit {
        constant: solution[0],
        per_metre,
        across: take(trend.plane),
        down: take(trend.plane),
    })
}

/// Makes every image relative to the same stable ground: subtracts from each
/// its median over the pixels where `area` is true. Returns `false`, changing
/// nothing, if any image has no data there.
pub fn reference_to(stack: &mut [Raster<f32>], area: &Raster<bool>) -> bool {
    let levels: Option<Vec<f64>> = stack
        .iter()
        .map(|image| {
            assert!(
                image.width == area.width && image.height == area.height,
                "rasters share a size"
            );
            let inside = image.data.iter().zip(&area.data);
            median(
                inside
                    .filter(|(v, on)| **on && crate::measured(**v).is_finite())
                    .map(|(v, _)| f64::from(*v))
                    .collect(),
            )
        })
        .collect();
    let Some(levels) = levels else { return false };
    for (image, level) in stack.iter_mut().zip(levels) {
        image
            .data
            .iter_mut()
            .for_each(|v| *v = crate::kept(crate::measured(*v) - level as f32));
    }
    true
}

/// How much each date still scatters over ground taken as still: 1.4826 times
/// the median absolute deviation over `area`, one value per image, NaN without
/// data. It is a floor for the noise elsewhere, since atmosphere differs more
/// the farther a point is from that ground. The first date of a series is zero
/// everywhere by construction and says nothing.
pub fn scatter_in(stack: &[Raster<f32>], area: &Raster<bool>) -> Vec<f64> {
    stack
        .iter()
        .map(|image| {
            assert!(
                image.width == area.width && image.height == area.height,
                "rasters share a size"
            );
            let inside: Vec<f64> = image
                .data
                .iter()
                .zip(&area.data)
                .filter(|(v, on)| **on && v.is_finite())
                .map(|(v, _)| f64::from(*v))
                .collect();
            let Some(centre) = median(inside.clone()) else {
                return f64::NAN;
            };
            let away = inside.iter().map(|v| (v - centre).abs()).collect();
            median(away).map_or(f64::NAN, |m| 1.4826 * m)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 120;
    const H: usize = 90;

    fn raster(f: impl Fn(f64, f64) -> f64) -> Raster<f32> {
        Raster {
            width: W,
            height: H,
            data: (0..W * H)
                .map(|k| f((k % W) as f64, (k / W) as f64) as f32)
                .collect(),
        }
    }

    fn hills(x: f64, y: f64) -> f64 {
        800.0 + 600.0 * libm::sin(x / 17.0) * libm::cos(y / 11.0) + 3.0 * x
    }

    fn bowl(x: f64, y: f64) -> f64 {
        -0.04 * libm::exp(-((x - 40.0).powi(2) + (y - 30.0).powi(2)) / (2.0 * 10.0f64.powi(2)))
    }

    const BOTH: Trend = Trend {
        height: true,
        plane: true,
    };

    #[test]
    fn removes_delay_and_tilt_and_keeps_the_subsidence() {
        let height = raster(hills);
        let noise = |x: f64, y: f64| 0.001 * libm::sin(12.9 * x + 78.2 * y);
        let mut image = raster(|x, y| {
            bowl(x, y) + noise(x, y) + 0.01 - 2.0e-5 * hills(x, y) + 0.015 * x / (W - 1) as f64
                - 0.008 * y / (H - 1) as f64
        });
        let fit = remove_trend(&mut image, &height, &raster(|_, _| 1.0), BOTH).unwrap();
        assert!((fit.per_metre + 2.0e-5).abs() < 5e-7, "{fit:?}");
        // The skirts of the bowl sit inside the noise and tilt the plane by
        // about half a millimetre across the image: the price of fitting it
        // from the same data.
        assert!((fit.across - 0.015).abs() < 7e-4, "{fit:?}");
        assert!((fit.down + 0.008).abs() < 7e-4, "{fit:?}");
        // What is left is the bowl and the noise; the rest is error of the fit.
        for (k, v) in image.data.iter().enumerate() {
            let (x, y) = ((k % W) as f64, (k / W) as f64);
            let error = f64::from(*v) - bowl(x, y) - noise(x, y);
            assert!(error.abs() < 0.001, "{k}: {error}");
        }
    }

    #[test]
    fn height_cannot_be_told_from_a_constant_on_flat_ground() {
        let mut image = raster(|x, _| 1e-4 * x);
        let before = image.clone();
        let flat = raster(|_, _| 500.0);
        let got = remove_trend(&mut image, &flat, &raster(|_, _| 1.0), BOTH);
        assert!(got.is_none() && image == before);
    }

    #[test]
    fn scatter_measures_the_noise_of_each_date() {
        // Evenly spread in ±a has a median absolute deviation of a/2.
        let spread = |a: f64| raster(move |x, y| a * (2.0 * ((x * 0.618 + y * 0.414) % 1.0) - 1.0));
        let area = Raster {
            width: W,
            height: H,
            data: vec![true; W * H],
        };
        let got = scatter_in(&[spread(0.004), spread(0.010)], &area);
        for (got, a) in got.iter().zip([0.004, 0.010]) {
            assert!((got / (1.4826 * a / 2.0) - 1.0).abs() < 0.05, "{got}");
        }
    }

    #[test]
    fn references_every_image_to_the_same_ground() {
        let mut stack = vec![raster(|x, _| 0.2 + bowl(x, 30.0)), raster(|_, _| -0.1)];
        let area = Raster {
            width: W,
            height: H,
            data: (0..W * H).map(|k| k % W > 100).collect(),
        };
        assert!(reference_to(&mut stack, &area));
        assert!(stack[0].data[119].abs() < 1e-6 && stack[1].data[0].abs() < 1e-6);
        assert!((f64::from(stack[0].data[30 * W + 40]) + 0.04).abs() < 1e-6);
        let nowhere = Raster {
            width: W,
            height: H,
            data: vec![false; W * H],
        };
        assert!(!reference_to(&mut stack, &nowhere));
    }
}
