//! Sentinel-1 burst reader, orbits and calibration.

pub mod annotation;
pub mod calibration;
#[cfg(not(target_arch = "wasm32"))]
pub mod dem;
pub mod fetch;
pub mod geodesy;
pub mod orbit;
pub mod tiff;
pub mod time;
pub mod xml;

/// Anything that can be wrong with an input file or a download.
#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    /// The file is not what it claims to be; the text says where.
    Format(String),
    /// The download tool failed or the server refused.
    Fetch(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn format(message: impl Into<String>) -> Self {
        Self::Format(message.into())
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Format(m) => write!(f, "bad input: {m}"),
            Self::Fetch(m) => write!(f, "download failed: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
