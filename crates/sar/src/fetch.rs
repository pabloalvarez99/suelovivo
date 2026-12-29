//! Catalogue search and polite, cached downloads from the Alaska Satellite
//! Facility.
//!
//! Transfers go through the system `curl`, which reads Earthdata credentials
//! from `~/.netrc` by itself: this code never sees them. Files are fetched one
//! at a time and never twice.

use std::collections::BTreeMap;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::Duration,
};

use crate::{Error, Result};

const SEARCH: &str = "https://api.daac.asf.alaska.edu/services/search/param";
/// How long and how many times to wait for a file the server is still making.
const WAIT: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 10 });
const MAX_WAITS: u32 = 60;

/// One burst of one pass, as the catalogue describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct BurstRecord {
    pub start_time: String,
    /// `ASCENDING` or `DESCENDING`.
    pub direction: String,
    /// Relative orbit (track).
    pub path: u32,
    /// Track, ESA burst number and subswath; equal across repeat passes.
    pub full_burst_id: String,
    /// Position inside its product, the index [`crate::annotation`] takes.
    pub burst_index: usize,
    pub data_url: String,
}

impl BurstRecord {
    pub fn metadata_url(&self) -> String {
        let stem = self
            .data_url
            .strip_suffix(".tiff")
            .unwrap_or(&self.data_url);
        format!("{stem}.xml")
    }
}

/// Bursts covering a point between two UTC times, oldest first. Needs no login.
pub fn search(latitude: f64, longitude: f64, start: &str, end: &str) -> Result<Vec<BurstRecord>> {
    let point = format!("intersectsWith=POINT({longitude} {latitude})");
    let mut command = curl();
    command.arg("--get").arg(SEARCH);
    for pair in [
        "platform=Sentinel-1",
        "processingLevel=BURST",
        "polarization=VV",
        "output=csv",
        &point,
        &format!("start={start}"),
        &format!("end={end}"),
    ] {
        command.arg("--data-urlencode").arg(pair);
    }
    let output = command.output()?;
    if !output.status.success() {
        return Err(failure("catalogue search", &output.stderr));
    }
    parse_csv(&String::from_utf8_lossy(&output.stdout))
}

/// Groups records into one time series per burst footprint, longest first.
/// Only the latest entry of each day is kept, in case a pass is listed twice.
pub fn series(records: &[BurstRecord]) -> Vec<Vec<BurstRecord>> {
    let mut bursts: BTreeMap<&str, BTreeMap<&str, &BurstRecord>> = BTreeMap::new();
    for r in records {
        let day = r.start_time.get(..10).unwrap_or(&r.start_time);
        bursts.entry(&r.full_burst_id).or_default().insert(day, r);
    }
    let mut out: Vec<Vec<BurstRecord>> = bursts
        .into_values()
        .map(|days| days.into_values().cloned().collect())
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.len()));
    out
}

fn parse_csv(text: &str) -> Result<Vec<BurstRecord>> {
    let mut lines = text.lines().map(split_csv);
    let header = lines
        .next()
        .ok_or_else(|| Error::format("empty catalogue answer"))?;
    let column = |name: &str| {
        header
            .iter()
            .position(|h| h == name)
            .ok_or_else(|| Error::format(format!("catalogue answer lacks {name:?}")))
    };
    let columns = [
        column("Start Time")?,
        column("Ascending or Descending?")?,
        column("Path Number")?,
        column("fullBurstID")?,
        column("burstIndex")?,
        column("URL")?,
    ];
    let mut records = lines
        .filter(|row| row.iter().any(|f| !f.is_empty()))
        .map(|row| {
            if row.len() != header.len() {
                return Err(Error::format(
                    "catalogue row has the wrong number of fields",
                ));
            }
            let field = |i: usize| row[columns[i]].clone();
            let bad = || Error::format("catalogue row has a bad number");
            Ok(BurstRecord {
                start_time: field(0),
                direction: field(1),
                path: field(2).parse().map_err(|_| bad())?,
                full_burst_id: field(3),
                burst_index: field(4).parse().map_err(|_| bad())?,
                data_url: field(5),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    records
        .sort_by(|a, b| (&a.start_time, &a.full_burst_id).cmp(&(&b.start_time, &b.full_burst_id)));
    Ok(records)
}

fn split_csv(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                if let Some(f) = fields.last_mut() {
                    f.push('"');
                }
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(String::new()),
            _ => {
                if let Some(f) = fields.last_mut() {
                    f.push(c);
                }
            }
        }
    }
    fields
}

fn curl() -> Command {
    let mut command = Command::new("curl");
    command.args([
        "--silent",
        "--show-error",
        "--fail",
        "--location",
        "--retry",
        "3",
        "--connect-timeout",
        "30",
        "--speed-limit",
        "1000",
        "--speed-time",
        "120",
    ]);
    command
}

fn failure(what: &str, stderr: &[u8]) -> Error {
    let detail = String::from_utf8_lossy(stderr);
    Error::Fetch(format!("{what}: {}", detail.trim()))
}

/// Downloads `url` into `cache`, unless it is already there.
///
/// The cached name is the URL path, so bursts of different products never
/// collide. A login page served with status 200 is recognised and refused.
pub fn download(url: &str, cache: &Path) -> Result<PathBuf> {
    let target = cache.join(cache_name(url)?);
    if target.metadata().is_ok_and(|m| m.len() > 0) {
        return Ok(target);
    }
    fs::create_dir_all(cache)?;
    // Appended, not substituted: `2.tiff` and `2.xml` must not share it.
    let mut partial = target.clone().into_os_string();
    partial.push(".part");
    let partial = PathBuf::from(partial);
    let cookies = cache.join(".cookies");
    let mut attempt = 0;
    let output = loop {
        let output = curl()
            .arg("--netrc-optional")
            .arg("--cookie")
            .arg(&cookies)
            .arg("--cookie-jar")
            .arg(&cookies)
            .args(["--write-out", "%{http_code}"])
            .arg("--output")
            .arg(&partial)
            .arg("--")
            .arg(url)
            .output()?;
        // ASF cuts bursts out of the product on first request and answers 202
        // until the file is ready.
        if output.stdout != b"202" {
            break output;
        }
        let _ = fs::remove_file(&partial);
        attempt += 1;
        if attempt == MAX_WAITS {
            return Err(Error::Fetch(
                "the server is still preparing the file; run again later".into(),
            ));
        }
        thread::sleep(WAIT);
    };
    let refused = !output.status.success() || is_html(&partial)?;
    if refused {
        let _ = fs::remove_file(&partial);
        return Err(failure(
            "is there an Earthdata login in ~/.netrc?",
            &output.stderr,
        ));
    }
    fs::rename(&partial, &target)?;
    Ok(target)
}

fn cache_name(url: &str) -> Result<String> {
    let rest = url
        .split_once("://")
        .map(|(_, r)| r.split(['?', '#']).next().unwrap_or(r))
        .ok_or_else(|| Error::format(format!("not a URL: {url:?}")))?;
    let path = rest.split_once('/').map_or("", |(_, p)| p);
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.starts_with('.') {
        return Err(Error::format(format!("URL has no file name: {url:?}")));
    }
    Ok(name)
}

fn is_html(path: &Path) -> Result<bool> {
    let mut head = Vec::new();
    match fs::File::open(path) {
        Ok(file) => file.take(256).read_to_end(&mut head)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let head = String::from_utf8_lossy(&head)
        .trim_start()
        .to_ascii_lowercase();
    Ok(head.starts_with("<!doctype html") || head.starts_with("<html"))
}

#[cfg(test)]
mod tests {
    use std::{io::Write, net::TcpListener, thread};

    use super::*;

    /// Serves each body once, on the loopback interface. A body starting with
    /// `202` is sent with that status.
    fn serve(bodies: Vec<&'static str>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        thread::spawn(move || {
            for body in bodies {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    if body.starts_with("202") { 202 } else { 200 },
                    body.len()
                )
                .unwrap();
            }
        });
        format!("http://{address}")
    }

    #[test]
    fn downloads_once_and_refuses_login_pages() {
        let cache = std::env::temp_dir().join(format!("suelovivo-fetch-{}", std::process::id()));
        let base = serve(vec!["burst bytes", "<!DOCTYPE html><p>Log in"]);
        let url = format!("{base}/S1A/IW2/VV/2.tiff");
        let first = download(&url, &cache).unwrap();
        assert_eq!(first.file_name().unwrap(), "S1A_IW2_VV_2.tiff");
        // The server has no second copy to give: this must come from the cache.
        assert_eq!(download(&url, &cache).unwrap(), first);
        assert_eq!(fs::read_to_string(&first).unwrap(), "burst bytes");
        assert!(download(&format!("{base}/S1A/IW2/VV/3.tiff"), &cache).is_err());
        assert!(!cache.join("S1A_IW2_VV_3.tiff").exists());
        fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn waits_while_the_server_prepares_a_file() {
        let cache = std::env::temp_dir().join(format!("suelovivo-wait-{}", std::process::id()));
        let base = serve(vec!["202 cutting", "202 cutting", "burst bytes"]);
        let file = download(&format!("{base}/S1A/IW2/VV/2.tiff"), &cache).unwrap();
        assert_eq!(fs::read_to_string(file).unwrap(), "burst bytes");
        fs::remove_dir_all(cache).unwrap();
    }

    #[test]
    fn records_group_into_one_series_per_burst() {
        let record = |id: &str, time: &str| BurstRecord {
            start_time: time.into(),
            direction: "DESCENDING".into(),
            path: 156,
            full_burst_id: id.into(),
            burst_index: 0,
            data_url: format!("https://x/{id}/{time}.tiff"),
        };
        let got = series(&[
            record("a", "2015-09-17T10:00:00Z"),
            record("b", "2015-08-24T10:00:03Z"),
            record("a", "2015-08-24T10:00:00Z"),
            record("a", "2015-09-17T10:00:01Z"),
        ]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].len(), 2);
        assert_eq!(got[0][0].start_time, "2015-08-24T10:00:00Z");
        assert_eq!(got[0][1].start_time, "2015-09-17T10:00:01Z");
    }

    #[test]
    fn reads_catalogue_rows() {
        let csv = "\"Path Number\",\"Start Time\",\"Ascending or Descending?\",\"URL\",\
                   \"fullBurstID\",\"burstIndex\",\"Note\"\n\
                   \"18\",\"2015-09-19T23:28:31Z\",\"ASCENDING\",\"https://x/VV/2.tiff\",\
                   \"018_038468_IW2\",\"2\",\"a, \"\"b\"\"\"\n";
        let records = parse_csv(csv).unwrap();
        assert_eq!(records[0].path, 18);
        assert_eq!(records[0].burst_index, 2);
        assert_eq!(records[0].metadata_url(), "https://x/VV/2.xml");
        assert!(parse_csv("<html>").is_err());
        let cut = format!("{csv}\"18\",\"broken\n");
        assert!(parse_csv(&cut).is_err());
    }
}
