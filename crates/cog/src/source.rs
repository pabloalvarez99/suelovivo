//! Where the bytes come from.

use crate::Error;

/// Random access to a file that may be far away.
pub trait RangeSource {
    /// Exactly `len` bytes starting at `offset`.
    ///
    /// # Errors
    /// If the range cannot be read in full.
    fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error>;

    /// Like [`read`](Self::read), but the range may run past the end of the
    /// file, in which case what exists is returned.
    ///
    /// # Errors
    /// If nothing can be read.
    fn read_up_to(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        self.read(offset, len)
    }
}

/// A whole file already in memory (tests, WebAssembly).
pub struct MemorySource(pub Vec<u8>);

impl RangeSource for MemorySource {
    fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        let start = usize::try_from(offset).map_err(|_| Error::Truncated)?;
        let end = start.checked_add(len).ok_or(Error::Truncated)?;
        self.0
            .get(start..end)
            .map(<[u8]>::to_vec)
            .ok_or(Error::Truncated)
    }

    fn read_up_to(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        let left = (self.0.len() as u64).saturating_sub(offset);
        self.read(offset, len.min(usize::try_from(left).unwrap_or(len)))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{Cached, FileSource, HttpSource};

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::RangeSource;
    use crate::Error;
    use std::fs::{self, File};
    use std::io::{Read, Seek, SeekFrom};
    use std::path::PathBuf;
    use std::process::Command;

    /// A local file.
    pub struct FileSource(pub PathBuf);

    impl RangeSource for FileSource {
        fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            let mut file = File::open(&self.0).map_err(|e| Error::Io(e.to_string()))?;
            file.seek(SeekFrom::Start(offset))
                .map_err(|e| Error::Io(e.to_string()))?;
            let mut out = vec![0; len];
            file.read_exact(&mut out).map_err(|_| Error::Truncated)?;
            Ok(out)
        }

        fn read_up_to(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            let size = fs::metadata(&self.0)
                .map_err(|e| Error::Io(e.to_string()))?
                .len();
            let left = usize::try_from(size.saturating_sub(offset)).unwrap_or(len);
            self.read(offset, len.min(left))
        }
    }

    /// HTTP range requests made by the system `curl`, which brings its own TLS
    /// and proxy settings and keeps this crate free of a network stack.
    pub struct HttpSource {
        url: String,
    }

    impl HttpSource {
        /// # Errors
        /// If the URL is not `http` or `https`.
        pub fn new(url: impl Into<String>) -> Result<Self, Error> {
            let url = url.into();
            if !(url.starts_with("https://") || url.starts_with("http://")) {
                return Err(Error::Io(format!("not an HTTP URL: {url}")));
            }
            Ok(Self { url })
        }
    }

    impl HttpSource {
        fn fetch(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            if len == 0 {
                return Ok(Vec::new());
            }
            let last = offset.checked_add(len as u64 - 1).ok_or(Error::Truncated)?;
            let out = Command::new("curl")
                .args(["--fail", "--silent", "--show-error", "--location"])
                .args(["--retry", "3", "--max-time", "120"])
                // A server that ignores the range answers with the whole file.
                .args(["--max-filesize", &len.to_string()])
                .args(["--write-out", "%{stderr}%{http_code}"])
                .args(["--range", &format!("{offset}-{last}")])
                .args(["--", &self.url])
                .output()
                .map_err(|e| Error::Io(format!("cannot run curl: {e}")))?;
            let status = String::from_utf8_lossy(&out.stderr);
            if !out.status.success() || !status.ends_with("206") {
                return Err(Error::Io(format!("{}: {}", self.url, status.trim())));
            }
            Ok(out.stdout)
        }
    }

    impl RangeSource for HttpSource {
        fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            let out = self.fetch(offset, len)?;
            if out.len() == len {
                Ok(out)
            } else {
                Err(Error::Truncated)
            }
        }

        fn read_up_to(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            self.fetch(offset, len)
        }
    }

    /// Keeps every range it has fetched in a directory, so nothing is
    /// downloaded twice. Use one directory per remote file.
    pub struct Cached<S> {
        inner: S,
        dir: PathBuf,
    }

    impl<S: RangeSource> Cached<S> {
        pub fn new(inner: S, dir: impl Into<PathBuf>) -> Self {
            Self {
                inner,
                dir: dir.into(),
            }
        }
    }

    impl<S: RangeSource> Cached<S> {
        fn through(
            &self,
            name: String,
            fetch: impl FnOnce() -> Result<Vec<u8>, Error>,
        ) -> Result<Vec<u8>, Error> {
            let path = self.dir.join(&name);
            // Files are renamed into place, so an existing one is complete.
            if let Ok(bytes) = fs::read(&path) {
                return Ok(bytes);
            }
            let bytes = fetch()?;
            fs::create_dir_all(&self.dir).map_err(|e| Error::Io(e.to_string()))?;
            let partial = self.dir.join(format!("{name}.part{}", std::process::id()));
            fs::write(&partial, &bytes)
                .and_then(|()| fs::rename(&partial, &path))
                .map_err(|e| Error::Io(e.to_string()))?;
            Ok(bytes)
        }
    }

    impl<S: RangeSource> RangeSource for Cached<S> {
        fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            self.through(format!("{offset}-{len}"), || self.inner.read(offset, len))
        }

        fn read_up_to(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
            self.through(format!("{offset}-upto-{len}"), || {
                self.inner.read_up_to(offset, len)
            })
        }
    }
}
