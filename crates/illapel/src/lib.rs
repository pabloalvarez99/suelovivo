//! From catalogue records to rings: the interferograms of the 2015 Illapel
//! earthquake, one image per orbit direction.
//!
//! The result is wrapped phase, for looking at. It is not displacement, carries
//! no margin of error and has not been compared with anything on the ground.

#![cfg(not(target_arch = "wasm32"))]

mod png;

use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use suelovivo_interferometry::{
    Geocoded, GeometryMap, Look, amplitude_shift, geocode, goldstein, interferogram,
    resample_secondary, spectral_diversity,
};
use suelovivo_sar::{
    annotation::Annotation,
    dem::Area,
    fetch::{self, BurstRecord},
    tiff,
};
use suelovivo_types::{Dem, Slc};

/// The mainshock (USGS event us20003k7a).
pub const EVENT: &str = "2015-09-16T22:54:32";
/// Catalogue window holding one pass before and one after, per direction.
pub const WINDOW: (&str, &str) = ("2015-08-20T00:00:00Z", "2015-09-30T00:00:00Z");
/// Points (latitude, longitude) along the coast whose bursts are processed.
pub const POINTS: [(f64, f64); 4] = [
    (-30.8, -71.4),
    (-31.2, -71.4),
    (-31.57, -71.5),
    (-32.0, -71.3),
];

/// Lines and samples averaged into one interferogram pixel, about 60 m.
const LOOKS: (usize, usize) = (4, 16);
/// Side of an output pixel, m.
const CELL_M: f64 = 90.0;
/// Below this the phase is noise and is painted grey.
pub const COHERENT: f32 = 0.35;
/// Margin around the burst footprint for the terrain model, degrees.
const MARGIN: f64 = 0.05;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

/// Terrain over an area: [`suelovivo_sar::dem::load`] in real use.
pub type Terrain<'a> = dyn Fn(Area) -> Result<Dem> + 'a;

/// The two passes of one burst around the event.
#[derive(Clone, Debug)]
pub struct Burst {
    pub before: BurstRecord,
    pub after: BurstRecord,
}

/// For every burst with a pass on both sides of the event, the last one before
/// and the first one after.
pub fn pairs(records: &[BurstRecord]) -> Vec<Burst> {
    fetch::series(records)
        .into_iter()
        .filter_map(|series| {
            let split = series.partition_point(|r| r.start_time.as_str() < EVENT);
            Some(Burst {
                before: series.get(split.checked_sub(1)?)?.clone(),
                after: series.get(split)?.clone(),
            })
        })
        .collect()
}

/// What one orbit direction produced.
#[derive(Debug)]
pub struct Product {
    pub image: PathBuf,
    pub report: PathBuf,
    /// Fraction of pixels with data whose phase is coherent.
    pub coherent: f64,
    /// West, south, east, north, degrees.
    pub bounds: [f64; 4],
    pub width: usize,
    pub height: usize,
    /// Wrapped phase, rad; NaN without data.
    pub phase: Vec<f32>,
}

/// One image of a burst and its annotation.
fn read(record: &BurstRecord, cache: &Path) -> Result<(Annotation, Slc)> {
    let swath = record.full_burst_id.rsplit('_').next().unwrap_or_default();
    let xml = fs::read_to_string(fetch::download(&record.metadata_url(), cache)?)?;
    let annotation = Annotation::parse_swath(&xml, Some((swath, "VV")))?;
    let data = fetch::download(&record.data_url, cache)?;
    let slc = tiff::read_burst(&data, &annotation, record.burst_index)?;
    Ok((annotation, slc))
}

/// Puts the second pass on the reference's clock. Times are only compared with
/// the orbit of their own image, and the chain looks for each ground point in
/// the second orbit starting from the time it was seen in the first one, which
/// for passes days apart is far outside that orbit.
fn align(reference: &Slc, secondary: &mut Slc) {
    let apart = (secondary.geometry.first_line_time - reference.geometry.first_line_time).round();
    secondary.geometry.first_line_time -= apart;
    for state in &mut secondary.geometry.orbit {
        state.time -= apart;
    }
    if let Some(tops) = &mut secondary.tops {
        tops.mid_time -= apart;
    }
}

/// Both passes of a burst, on one clock.
fn read_pair(burst: &Burst, cache: &Path) -> Result<(Annotation, Slc, Slc)> {
    let (annotation, reference) = read(&burst.before, cache)?;
    let (_, mut secondary) = read(&burst.after, cache)?;
    align(&reference, &mut secondary);
    Ok((annotation, reference, secondary))
}

/// The ground rectangle of one burst, from the annotation's geolocation grid.
fn footprint(a: &Annotation, index: usize) -> Result<Area> {
    // Grid rows sit at burst boundaries; one line of slack catches both.
    let first = (index * a.lines_per_burst) as i64 - 1;
    let last = first + a.lines_per_burst as i64 + 1;
    let inside = a.grid.iter().filter(|p| (first..=last).contains(&p.line));
    let mut area = Area {
        north: -90.0,
        west: 180.0,
        south: 90.0,
        east: -180.0,
    };
    for p in inside {
        area.north = area.north.max(p.latitude + MARGIN);
        area.south = area.south.min(p.latitude - MARGIN);
        area.east = area.east.max(p.longitude + MARGIN);
        area.west = area.west.min(p.longitude - MARGIN);
    }
    if area.south >= area.north {
        return Err("the annotation has no geolocation grid for this burst".into());
    }
    Ok(area)
}

/// Interferogram of one burst, `before · conj(after)`, and a line for the
/// report.
fn process(burst: &Burst, cache: &Path, terrain: &Terrain) -> Result<(Geocoded, String)> {
    let (annotation, reference, secondary) = read_pair(burst, cache)?;
    let dem = terrain(footprint(&annotation, burst.before.burst_index)?)?;
    let map = GeometryMap::new(&reference, &secondary, &dem, 8, 16);
    let geometric = resample_secondary(&reference, &secondary, &map, (0.0, 0.0));
    let found = amplitude_shift(&reference, &geometric);
    drop(geometric);
    let shift = found.unwrap_or((0.0, 0.0));
    let resampled = resample_secondary(&reference, &secondary, &map, shift);
    let mut image = interferogram(&reference, &resampled, &map, LOOKS);
    image.phase = goldstein(&image.phase, 0.5);
    let grid = geocode(&image, CELL_M).ok_or("nothing to geocode")?;
    let how = match found {
        Some(_) => format!(
            "measured shift {:+.3} lines, {:+.3} samples",
            shift.0, shift.1
        ),
        None => "no correlation peak: orbits and terrain only".into(),
    };
    let note = format!(
        "  burst {} ({} and {}): {how}\n",
        burst.before.full_burst_id,
        &burst.before.start_time[..10],
        &burst.after.start_time[..10],
    );
    Ok((grid, note))
}

/// Checks the azimuth alignment in the overlap of consecutive bursts of one
/// pass. Reported, not applied: a large value says the rings may step there.
fn overlap(early: &Burst, late: &Burst, cache: &Path, terrain: &Terrain) -> Result<Option<String>> {
    let (a, early_reference, early_secondary) = read_pair(early, cache)?;
    let (b, late_reference, late_secondary) = read_pair(late, cache)?;
    let start = |a: &Annotation, i: usize| a.bursts[i].azimuth_time;
    let offset = (start(&b, late.before.burst_index) - start(&a, early.before.burst_index))
        / a.line_interval;
    let offset = offset.round();
    if !(1.0..a.lines_per_burst as f64).contains(&offset) {
        return Ok(None);
    }
    let lines = a.lines_per_burst - offset as usize;
    let resample = |reference: &Slc, secondary: &Slc, annotation: &Annotation, index: usize| {
        let dem = terrain(footprint(annotation, index)?)?;
        let map = GeometryMap::new(reference, secondary, &dem, 8, 16);
        let geometric = resample_secondary(reference, secondary, &map, (0.0, 0.0));
        let shift = amplitude_shift(reference, &geometric).unwrap_or((0.0, 0.0));
        Ok::<_, Error>(resample_secondary(reference, secondary, &map, shift))
    };
    let first = resample(
        &early_reference,
        &early_secondary,
        &a,
        early.before.burst_index,
    )?;
    let second = resample(
        &late_reference,
        &late_secondary,
        &b,
        late.before.burst_index,
    )?;
    let measured = spectral_diversity(
        &Look {
            reference: &early_reference,
            secondary: &first,
            first_line: offset as usize,
        },
        &Look {
            reference: &late_reference,
            secondary: &second,
            first_line: 0,
        },
        lines,
    );
    Ok(measured.map(|d| {
        format!(
            "  overlap {} / {}: residual {:+.4} lines, agreement {:.2}\n",
            early.before.full_burst_id, late.before.full_burst_id, d.lines, d.agreement
        )
    }))
}

/// Phase as a colour circle; grey where incoherent, white without data.
fn colour(phase: f32, coherence: f32) -> [u8; 3] {
    if !phase.is_finite() || !coherence.is_finite() {
        return [255, 255, 255];
    }
    if coherence < COHERENT {
        let g = 90 + (coherence.max(0.0) * 120.0) as u8;
        return [g, g, g];
    }
    let channel = |turn: f64| {
        let c = libm::cos(f64::from(phase) - turn * TAU / 3.0);
        (128.0 + 127.0 * c).round() as u8
    };
    [channel(0.0), channel(1.0), channel(2.0)]
}

/// Pastes the bursts of one direction on a common grid, the most coherent one
/// winning where they overlap.
fn mosaic(parts: &[Geocoded]) -> ([f64; 4], usize, usize, Vec<f32>, Vec<f32>) {
    let mut bounds = [180.0f64, 90.0, -180.0, -90.0];
    for p in parts {
        bounds = [
            bounds[0].min(p.bounds[0]),
            bounds[1].min(p.bounds[1]),
            bounds[2].max(p.bounds[2]),
            bounds[3].max(p.bounds[3]),
        ];
    }
    let [west, south, east, north] = bounds;
    let dlat = CELL_M / 111_195.0;
    let dlon = dlat / libm::cos((south + north) * 0.5 * PI / 180.0);
    let width = ((east - west) / dlon).ceil() as usize;
    let height = ((north - south) / dlat).ceil() as usize;
    let mut phase = vec![f32::NAN; width * height];
    let mut coherence = vec![f32::NAN; width * height];
    for p in parts {
        let (w, h) = (p.phase.width, p.phase.height);
        let px = (p.bounds[2] - p.bounds[0]) / w as f64;
        let py = (p.bounds[3] - p.bounds[1]) / h as f64;
        for (k, (out, best)) in phase.iter_mut().zip(&mut coherence).enumerate() {
            let lon = west + ((k % width) as f64 + 0.5) * dlon;
            let lat = north - ((k / width) as f64 + 0.5) * dlat;
            let x = (lon - p.bounds[0]) / px;
            let y = (p.bounds[3] - lat) / py;
            if x < 0.0 || y < 0.0 || x >= w as f64 || y >= h as f64 {
                continue;
            }
            let i = y as usize * w + x as usize;
            let c = p.coherence.data[i];
            if c.is_finite() && p.phase.data[i].is_finite() && (best.is_nan() || c > *best) {
                *best = c;
                *out = p.phase.data[i];
            }
        }
    }
    let grid = [
        west,
        north - height as f64 * dlat,
        west + width as f64 * dlon,
        north,
    ];
    (grid, width, height, phase, coherence)
}

/// Downloads what is missing into `cache` and writes, per orbit direction,
/// `illapel-<direction>.png` and a text report into `out`.
pub fn run(
    records: &[BurstRecord],
    cache: &Path,
    out: &Path,
    terrain: &Terrain,
    log: &mut dyn FnMut(&str),
) -> Result<Vec<Product>> {
    let mut directions: BTreeMap<String, Vec<Burst>> = BTreeMap::new();
    for burst in pairs(records) {
        directions
            .entry(burst.before.direction.to_ascii_lowercase())
            .or_default()
            .push(burst);
    }
    if directions.is_empty() {
        return Err("no burst has a pass both before and after the earthquake".into());
    }
    fs::create_dir_all(out)?;
    let mut products = Vec::new();
    for (direction, mut bursts) in directions {
        // A fixed order, so that equal inputs give equal files.
        bursts.sort_by(|a, b| a.before.full_burst_id.cmp(&b.before.full_burst_id));
        let mut parts = Vec::new();
        let mut notes = String::new();
        for burst in &bursts {
            log(&format!(
                "{direction}: burst {}",
                burst.before.full_burst_id
            ));
            let (grid, note) = process(burst, cache, terrain)?;
            notes.push_str(&note);
            parts.push(grid);
        }
        // Burst numbers grow with time in both directions.
        for early in &bursts {
            let next = bursts
                .iter()
                .find(|late| consecutive(&early.before, &late.before));
            if let Some(late) = next
                && let Some(line) = overlap(early, late, cache, terrain)?
            {
                notes.push_str(&line);
            }
        }

        let (bounds, width, height, phase, coherence) = mosaic(&parts);
        let rgb: Vec<u8> = phase
            .iter()
            .zip(&coherence)
            .flat_map(|(&p, &c)| colour(p, c))
            .collect();
        let image = out.join(format!("illapel-{direction}.png"));
        png::write(&image, width, height, &rgb)?;
        let data = coherence.iter().filter(|c| c.is_finite()).count();
        if data == 0 {
            return Err(format!("{direction}: no pixel has data").into());
        }
        let good = coherence.iter().filter(|&&c| c >= COHERENT).count();
        let coherent = good as f64 / data as f64;

        let mut text = String::new();
        let _ = write!(
            text,
            "Illapel earthquake, {EVENT} UTC: {direction} interferogram\n\n\
             {notes}\n\
             West {:.4}, south {:.4}, east {:.4}, north {:.4}; {width}x{height} pixels of {CELL_M} m.\n\
             Coherent pixels: {:.0} % of those with data. Grey is incoherent, white has no data.\n\n\
             Wrapped phase, before times conjugate of after: one colour cycle is half a\n\
             wavelength (27.7 mm) of change in distance to the satellite, along its line of\n\
             sight. It is not vertical motion. It also contains differences of the atmosphere\n\
             between the two dates and errors of the orbits and the terrain model. No margin\n\
             of error is estimated and nothing here has been compared with GPS.\n\n\
             Contains modified Copernicus Sentinel data 2015, retrieved from ASF DAAC.\n\
             Terrain: Copernicus DEM GLO-30, (c) DLR e.V. 2010-2014 and (c) Airbus Defence\n\
             and Space GmbH 2014-2018, provided under COPERNICUS by the European Union and\n\
             ESA; all rights reserved. Geoid: EGM2008 (US NGA).\n",
            bounds[0],
            bounds[1],
            bounds[2],
            bounds[3],
            coherent * 100.0,
        );
        let report = out.join(format!("illapel-{direction}.txt"));
        fs::write(&report, text)?;
        products.push(Product {
            image,
            report,
            coherent,
            bounds,
            width,
            height,
            phase,
        });
    }
    Ok(products)
}

/// Same track and swath, next burst.
fn consecutive(a: &BurstRecord, b: &BurstRecord) -> bool {
    let number = |id: &str| {
        let mut parts = id.split('_');
        let track = parts.next()?.to_owned();
        let burst: u32 = parts.next()?.parse().ok()?;
        Some((track, burst, parts.next()?.to_owned()))
    };
    match (number(&a.full_burst_id), number(&b.full_burst_id)) {
        (Some(a), Some(b)) => a.0 == b.0 && a.1 + 1 == b.1 && a.2 == b.2,
        _ => false,
    }
}
