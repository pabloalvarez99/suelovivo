//! The whole command path on simulated files in the format ASF serves: a
//! burst metadata wrapper around the SLC annotation and a `CInt16` TIFF per
//! burst. They are placed in the download cache under the names the real files
//! would take, so nothing touches the network.

use std::{
    f64::consts::{PI, TAU},
    fmt::Write as _,
    fs,
    path::Path,
};

use suelovivo_illapel::{pairs, run};
use suelovivo_sar::fetch::BurstRecord;
use suelovivo_synth::{Deformation, Scene, Truth};
use suelovivo_types::{RangePolynomial, SPEED_OF_LIGHT, Slc};

const BURSTS: usize = 2;
const PEAK: f64 = -0.09;

fn scene(heading: f64) -> Scene {
    Scene {
        latitude: -31.57,
        longitude: -71.45,
        heading,
        base_height: 300.0,
        bursts: BURSTS,
        lines: 384,
        samples: 1536,
        deformation: vec![Deformation::Gaussian {
            east: 0.0,
            north: 0.0,
            radius: 1500.0,
            peak: [0.0, 0.0, PEAK],
        }],
        temporal_coherence: 0.85,
        ..Scene::default()
    }
}

fn utc(date: &str, seconds: f64) -> String {
    let s = 36_000.0 + seconds;
    assert!((0.0..86_400.0).contains(&s), "{seconds}");
    let (h, m) = ((s / 3600.0) as u32, (s / 60.0) as u32 % 60);
    format!("{date}T{h:02}:{m:02}:{:09.6}", s % 60.0)
}

/// An annotation of all the bursts, wrapped the way ASF wraps it.
fn metadata(date: &str, zero: f64, swath: &str, images: &[Slc], truth: &[Truth]) -> String {
    let first = &images[0];
    let (g, tops) = (&first.geometry, first.tops.unwrap());
    let (lines, samples) = (first.samples.height, first.samples.width);
    let near = 2.0 * g.near_range / SPEED_OF_LIGHT;
    // The simulator counts from its own epoch: keep only the time of day.
    let utc = |date: &str, seconds: f64| utc(date, seconds - zero);
    let polynomial = |p: RangePolynomial| {
        (
            format!("<t0>{:e}</t0>", p.tau0),
            format!("{:e} {:e} {:e}", p.c[0], p.c[1], p.c[2]),
        )
    };
    let [mut bursts, mut rates, mut doppler, mut orbit, mut grid]: [String; 5] = Default::default();
    for (i, image) in images.iter().enumerate() {
        let start = image.geometry.first_line_time;
        let valid = |v: usize| vec![v.to_string(); lines].join(" ");
        let _ = write!(
            bursts,
            "<burst><azimuthTime>{}</azimuthTime><firstValidSample>{}</firstValidSample>\
             <lastValidSample>{}</lastValidSample></burst>",
            utc(date, start),
            valid(0),
            valid(samples - 1),
        );
        let t = image.tops.unwrap();
        let when = utc(date, t.mid_time);
        let (t0, c) = polynomial(t.fm_rate);
        let _ = write!(
            rates,
            "<azimuthFmRate><azimuthTime>{when}</azimuthTime>{t0}\
             <azimuthFmRatePolynomial count=\"3\">{c}</azimuthFmRatePolynomial></azimuthFmRate>"
        );
        let (t0, c) = polynomial(t.doppler_centroid);
        let _ = write!(
            doppler,
            "<dcEstimate><azimuthTime>{when}</azimuthTime>{t0}\
             <dataDcPolynomial count=\"3\">{c}</dataDcPolynomial></dcEstimate>"
        );
        // Grid points at the corners of each burst.
        for line in [0, lines - 1] {
            for sample in [0, samples - 1] {
                let p = line * samples + sample;
                let _ = write!(
                    grid,
                    "<geolocationGridPoint><azimuthTime>{}</azimuthTime>\
                     <slantRangeTime>{near:e}</slantRangeTime><line>{}</line>\
                     <pixel>{sample}</pixel><latitude>{}</latitude><longitude>{}</longitude>\
                     <height>{}</height></geolocationGridPoint>",
                    utc(date, start),
                    i * lines + line,
                    truth[i].latitude.data[p],
                    truth[i].longitude.data[p],
                    truth[i].height.data[p],
                );
            }
        }
    }
    for v in &g.orbit {
        let xyz = |n: &str, a: [f64; 3]| {
            format!("<{n}><x>{}</x><y>{}</y><z>{}</z></{n}>", a[0], a[1], a[2])
        };
        let _ = write!(
            orbit,
            "<orbit><time>{}</time>{}{}</orbit>",
            utc(date, v.time),
            xyz("position", v.position),
            xyz("velocity", v.velocity),
        );
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<burst><metadata><product>\
         <swath>{swath}</swath><polarisation>VV</polarisation><content>\
         <adsHeader><swath>{swath}</swath><polarisation>VV</polarisation></adsHeader>\
         <generalAnnotation><productInformation><radarFrequency>{:e}</radarFrequency>\
         <rangeSamplingRate>{:e}</rangeSamplingRate>\
         <azimuthSteeringRate>{}</azimuthSteeringRate></productInformation>\
         <orbitList>{orbit}</orbitList><azimuthFmRateList>{rates}</azimuthFmRateList>\
         </generalAnnotation><imageAnnotation><imageInformation>\
         <slantRangeTime>{near:e}</slantRangeTime>\
         <azimuthTimeInterval>{:e}</azimuthTimeInterval></imageInformation></imageAnnotation>\
         <dopplerCentroid><dcEstimateList>{doppler}</dcEstimateList></dopplerCentroid>\
         <swathTiming><linesPerBurst>{lines}</linesPerBurst>\
         <samplesPerBurst>{samples}</samplesPerBurst><burstList>{bursts}</burstList></swathTiming>\
         <geolocationGrid><geolocationGridPointList>{grid}</geolocationGridPointList>\
         </geolocationGrid></content></product></metadata></burst>\n",
        SPEED_OF_LIGHT / g.wavelength,
        SPEED_OF_LIGHT / (2.0 * g.range_spacing),
        tops.steering_rate.to_degrees(),
        g.line_interval,
    )
}

/// A little-endian TIFF of complex 16-bit integers, one strip per row.
fn tiff(path: &Path, image: &Slc) {
    let (w, h) = (image.samples.width, image.samples.height);
    let mut peak = 0.0f32;
    for s in &image.samples.data {
        peak = peak.max(s.re.abs()).max(s.im.abs());
    }
    let scale = 30_000.0 / peak;
    let mut out = vec![b'I', b'I', 42, 0, 0, 0, 0, 0];
    let mut offsets = Vec::new();
    for row in 0..h {
        offsets.push(out.len() as u32);
        for s in image.samples.row(row) {
            for v in [s.re, s.im] {
                out.extend_from_slice(&((v * scale).round() as i16).to_le_bytes());
            }
        }
    }
    let table = out.len() as u32;
    for o in &offsets {
        out.extend_from_slice(&o.to_le_bytes());
    }
    let directory = out.len() as u32;
    let entries: [(u16, u32, u32); 8] = [
        (256, 1, w as u32),
        (257, 1, h as u32),
        (258, 1, 32),
        (259, 1, 1),
        (273, h as u32, table),
        (277, 1, 1),
        (278, 1, 1),
        (339, 1, 5),
    ];
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, count, value) in entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&[0; 4]);
    out[4..8].copy_from_slice(&directory.to_le_bytes());
    fs::write(path, out).unwrap();
}

#[test]
fn simulated_downloads_become_rings_that_match_the_ground_motion() {
    let root = std::env::temp_dir().join(format!("suelovivo-illapel-{}", std::process::id()));
    let (cache, out) = (root.join("cache"), root.join("out"));
    fs::create_dir_all(&cache).unwrap();

    let mut records = Vec::new();
    let mut worlds = Vec::new();
    // Real track, swath and dates; the burst numbers only need to be consecutive.
    for (direction, heading, track, dates) in [
        ("DESCENDING", -167.0, "156", ["2015-08-24", "2015-09-17"]),
        ("ASCENDING", -13.0, "018", ["2015-08-26", "2015-09-19"]),
    ] {
        let scene = scene(heading);
        let pair = scene.generate();
        for (date, images) in dates.into_iter().zip([&pair.reference, &pair.secondary]) {
            let zero = pair.reference[0].geometry.first_line_time;
            let xml = metadata(date, zero, "IW2", images, &pair.truth);
            for (n, image) in images.iter().enumerate() {
                let id = format!("{track}_{}_IW2", 100 + n);
                let name = format!("{id}_{date}");
                fs::write(cache.join(format!("{name}.xml")), &xml).unwrap();
                tiff(&cache.join(format!("{name}.tiff")), image);
                records.push(BurstRecord {
                    start_time: format!("{date}T10:00:00Z"),
                    direction: direction.into(),
                    path: track.parse().unwrap(),
                    full_burst_id: id,
                    burst_index: n,
                    data_url: format!("https://simulated.invalid/{name}.tiff"),
                });
            }
        }
        worlds.push((direction.to_ascii_lowercase(), pair));
    }
    assert_eq!(pairs(&records).len(), 2 * BURSTS);

    let dems: Vec<_> = worlds.iter().map(|w| w.1.dem.clone()).collect();
    let terrain = move |_| {
        // Both simulated passes share the ground, so either model covers it.
        Ok(dems[0].clone())
    };
    let products = run(&records, &cache, &out, &terrain, &mut |_| {}).unwrap();
    assert_eq!(products.len(), 2);

    for product in products {
        let direction = if product.image.to_string_lossy().contains("ascending") {
            "ascending"
        } else {
            "descending"
        };
        let pair = &worlds.iter().find(|w| w.0 == direction).unwrap().1;
        let [west, south, east, north] = product.bounds;
        let (mut sum, mut count, mut low, mut high) = (0.0, 0usize, 0.0f64, 0.0f64);
        for truth in &pair.truth {
            for p in (0..truth.latitude.data.len()).step_by(97) {
                let x = (truth.longitude.data[p] - west) / (east - west) * product.width as f64;
                let y = (north - truth.latitude.data[p]) / (north - south) * product.height as f64;
                if x < 0.0 || y < 0.0 || x >= product.width as f64 || y >= product.height as f64 {
                    continue;
                }
                let found = f64::from(product.phase[y as usize * product.width + x as usize]);
                if !found.is_finite() {
                    continue;
                }
                let injected = f64::from(truth.deformation_phase.data[p]);
                let d = (found - injected + PI).rem_euclid(TAU) - PI;
                sum += d * d;
                count += 1;
                low = low.min(injected);
                high = high.max(injected);
            }
        }
        let rms = (sum / count as f64).sqrt();
        println!(
            "{direction}: {rms:.3} rad rms over {count}, coherent {:.2}",
            product.coherent
        );
        // More than two rings, recovered with the right sign and place.
        assert!(high - low > 2.0 * TAU);
        assert!(count > 1000, "{count}");
        assert!(rms < 0.6, "{rms}");
        assert!(product.coherent > 0.8, "{}", product.coherent);
        let png = fs::read(&product.image).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let report = fs::read_to_string(&product.report).unwrap();
        assert!(report.contains("not vertical motion"));
        assert!(report.contains("overlap"), "{report}");
        println!("{report}");
    }
    fs::remove_dir_all(root).unwrap();
}
