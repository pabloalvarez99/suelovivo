//! Coregistration, interferograms and coherence.
//!
//! The chain for one pair: [`GeometryMap::new`] from orbits and terrain,
//! [`resample_secondary`], a measured correction ([`amplitude_shift`], and
//! [`spectral_diversity`] where bursts overlap), [`interferogram`] and
//! optionally [`goldstein`]; [`geocode`] puts the result north-up.

mod coregister;
pub mod fft;
pub mod geo;
mod geocode;
mod goldstein;
mod interferogram;
mod par;
mod refine;
mod resample;
mod tops;

pub use coregister::{GeometryMap, Node, resample as resample_secondary};
pub use geocode::{Geocoded, geocode, line_of_sight};
pub use goldstein::goldstein;
pub use interferogram::{Interferogram, interferogram};
pub use refine::{Diversity, Look, amplitude_shift, spectral_diversity};
pub use resample::Sinc;
pub use tops::{Ramp, RampColumn};
