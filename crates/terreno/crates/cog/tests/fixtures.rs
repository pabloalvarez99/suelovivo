//! Files written by GDAL (`scripts/make_fixtures.py`), checked against the
//! formula that produced their pixels.

use terreno_cog::{Cog, Error, FileSource, MemorySource};

const W: usize = 70;
const H: usize = 45;

fn path(name: &str) -> std::path::PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "tests/data", name]
        .iter()
        .collect()
}

fn open(name: &str) -> Cog<FileSource> {
    Cog::open(FileSource(path(name))).expect(name)
}

fn expected(kind: &str, x: usize, y: usize) -> f32 {
    let v = (7 * x + 131 * y + (x * y) % 17) as i64;
    match kind {
        "u8" => (v % 256) as f32,
        "i16" => (v - 3000) as f32,
        "u16" => (v * 9 % 65536) as f32,
        "i32" => (v * 100_003 - (1 << 28)) as f32,
        _ => v as f32 * 0.125 - 300.0,
    }
}

#[test]
fn every_sample_type_and_layout_matches_the_formula() {
    for (name, kind) in [
        ("u8_deflate.tif", "u8"),
        ("i16_deflate.tif", "i16"),
        ("u16_deflate.tif", "u16"),
        ("i32_deflate.tif", "i32"),
        ("f32_deflate.tif", "f32"),
        ("f64_deflate.tif", "f64"),
        ("f32_plain.tif", "f32"),
        ("i16_plain_big_endian.tif", "i16"),
        ("u16_big_endian_bigtiff.tif", "u16"),
        ("f32_big_endian.tif", "f32"),
    ] {
        let pixels = open(name).read(0, 0, 0, W, H).expect(name);
        for y in 0..H {
            for x in 0..W {
                assert_eq!(pixels[y * W + x], expected(kind, x, y), "{name} {x},{y}");
            }
        }
    }
}

#[test]
fn a_window_across_tiles_equals_the_same_part_of_the_image() {
    let cog = open("f32_deflate.tif");
    let window = cog.read(0, 29, 13, 37, 22).unwrap();
    for y in 0..22 {
        for x in 0..37 {
            assert_eq!(window[y * 37 + x], expected("f32", x + 29, y + 13));
        }
    }
}

#[test]
fn georeference_and_projection_code_are_read() {
    let cog = open("i16_deflate.tif");
    let t = cog.levels()[0].transform;
    assert_eq!((t.x0, t.y0, t.dx, t.dy), (-72.0, -38.0, 0.01, 0.02));
    assert_eq!(cog.epsg(), Some(4326));
}

#[test]
fn nodata_and_missing_tiles_become_nan() {
    let pixels = open("i16_nodata.tif").read(0, 0, 0, W, H).unwrap();
    assert!(pixels[3 * W + 5].is_nan());
    assert_eq!(pixels.iter().filter(|v| v.is_nan()).count(), 1);

    let pixels = open("i16_sparse.tif").read(0, 0, 0, W, H).unwrap();
    assert_eq!(pixels[0], expected("i16", 0, 0));
    assert!(pixels[W * H - 1].is_nan());
}

#[test]
fn what_is_not_supported_is_an_error_not_wrong_data() {
    assert_eq!(
        Cog::open(FileSource(path("u8_lzw.tif"))).err(),
        Some(Error::Unsupported("compression"))
    );
    assert!(open("u8_deflate.tif").read(0, 60, 0, 20, 1).is_err());
}

#[test]
fn damaged_files_fail_cleanly() {
    let good = std::fs::read(path("f32_deflate.tif")).unwrap();
    for keep in (0..good.len()).step_by(37) {
        if let Ok(cog) = Cog::open(MemorySource(good[..keep].to_vec())) {
            let _ = cog.read(0, 0, 0, W, H);
        }
    }
    // Every single byte of the header region flipped, one at a time.
    for i in 0..good.len().min(1200) {
        let mut bad = good.clone();
        bad[i] ^= 0xff;
        if let Ok(cog) = Cog::open(MemorySource(bad)) {
            let level = cog.levels()[0];
            let _ = cog.read(0, 0, 0, level.width.min(W), level.height.min(H));
        }
    }
}
