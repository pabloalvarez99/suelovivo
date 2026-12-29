//! Orbit state vectors: reading precise orbit files and interpolating them.

use suelovivo_types::StateVector;

use crate::{Error, Result, time::parse_utc, xml};

/// Reads an `AUX_POEORB` or `AUX_RESORB` file (Earth Explorer XML).
pub fn parse_eof(source: &str) -> Result<Vec<StateVector>> {
    let root = xml::parse(source)?;
    let mut list = Vec::new();
    root.find_all("OSV", &mut list);
    let vectors: Vec<StateVector> = list
        .iter()
        .map(|osv| {
            Ok(StateVector {
                time: parse_utc(&osv.path("UTC")?.text)?,
                position: [osv.number("X")?, osv.number("Y")?, osv.number("Z")?],
                velocity: [osv.number("VX")?, osv.number("VY")?, osv.number("VZ")?],
            })
        })
        .collect::<Result<_>>()?;
    check(&vectors)?;
    Ok(vectors)
}

pub(crate) fn check(vectors: &[StateVector]) -> Result<()> {
    if vectors.len() < 4 {
        return Err(Error::format("an orbit needs at least four state vectors"));
    }
    let finite = |v: &StateVector| {
        let mut values = v.position.iter().chain(&v.velocity).chain([&v.time]);
        values.all(|x| x.is_finite())
    };
    if !vectors.iter().all(finite) {
        return Err(Error::format("orbit values must be finite"));
    }
    if vectors.windows(2).any(|w| w[0].time >= w[1].time) {
        return Err(Error::format("orbit times do not increase"));
    }
    Ok(())
}

/// The vectors within `margin` seconds of the interval `start..=stop`.
pub fn window(vectors: &[StateVector], start: f64, stop: f64, margin: f64) -> Vec<StateVector> {
    vectors
        .iter()
        .filter(|v| v.time >= start - margin && v.time <= stop + margin)
        .copied()
        .collect()
}

/// Position and velocity at `time`, by Hermite interpolation through the two
/// state vectors on each side (degree seven).
///
/// Returns `None` outside the span of the orbit: it never extrapolates.
pub fn interpolate(vectors: &[StateVector], time: f64) -> Option<StateVector> {
    const POINTS: usize = 4;
    let (first, last) = (vectors.first()?, vectors.last()?);
    if vectors.len() < POINTS || !(first.time..=last.time).contains(&time) {
        return None;
    }
    let after = vectors.partition_point(|v| v.time < time);
    let start = after.saturating_sub(POINTS / 2).min(vectors.len() - POINTS);
    let nodes = &vectors[start..start + POINTS];
    let mut position = [0.0; 3];
    let mut velocity = [0.0; 3];
    for (i, node) in nodes.iter().enumerate() {
        // Lagrange basis L_i, its derivative here and at its own node.
        let (mut l, mut dl, mut dl_node) = (1.0, 0.0, 0.0);
        for (j, other) in nodes.iter().enumerate() {
            if i != j {
                let span = node.time - other.time;
                let factor = (time - other.time) / span;
                dl = dl * factor + l / span;
                l *= factor;
                dl_node += 1.0 / span;
            }
        }
        let x = time - node.time;
        let h = (1.0 - 2.0 * x * dl_node) * l * l;
        let dh = -2.0 * dl_node * l * l + (1.0 - 2.0 * x * dl_node) * 2.0 * l * dl;
        let k = x * l * l;
        let dk = l * l + x * 2.0 * l * dl;
        for axis in 0..3 {
            position[axis] += h * node.position[axis] + k * node.velocity[axis];
            velocity[axis] += dh * node.position[axis] + dk * node.velocity[axis];
        }
    }
    Some(StateVector {
        time,
        position,
        velocity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(t: f64) -> StateVector {
        let (r, w) = (7.07e6, 1.06e-3);
        StateVector {
            time: t,
            position: [r * libm::cos(w * t), r * libm::sin(w * t), 0.0],
            velocity: [-r * w * libm::sin(w * t), r * w * libm::cos(w * t), 0.0],
        }
    }

    #[test]
    fn follows_a_circular_orbit_to_micrometres() {
        let vectors: Vec<_> = (0..30).map(|i| circle(10.0 * f64::from(i))).collect();
        for i in 0..1000 {
            let t = 0.29 * f64::from(i);
            let (got, want) = (interpolate(&vectors, t).unwrap(), circle(t));
            for a in 0..3 {
                assert!((got.position[a] - want.position[a]).abs() < 1e-6, "{t}");
                assert!((got.velocity[a] - want.velocity[a]).abs() < 1e-6, "{t}");
            }
        }
        let mut broken = vectors.clone();
        broken[3].time = f64::NAN;
        assert!(check(&broken).is_err());
        assert!(interpolate(&vectors, -1.0).is_none());
        assert!(interpolate(&vectors, 291.0).is_none());
    }
}
