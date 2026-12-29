//! Projections against PROJ 9 (through pyproj), sampling against a surface
//! whose cell means are known exactly.

use terreno_cog::{Cog, MemorySource};
use terreno_height::{Grid, LocalPlane, Utm, glo30_tile};

/// `(lon, lat, zone, south, easting, northing)` from `pyproj`.
const UTM: [(f64, f64, u8, bool, f64, f64); 8] = [
    (-72.6, -38.74, 18, true, 708_591.997_4, 5_709_340.456_0),
    (-70.66, -33.45, 19, true, 345_713.154_3, 6_297_592.028_4),
    (-72.07, -45.57, 18, true, 728_625.838_9, 4_949_550.351_6),
    (-75.0, 0.0, 18, false, 500_000.0, 0.0),
    (2.35, 48.85, 31, false, 452_314.891_2, 5_410_984.887_6),
    (178.9, -17.0, 60, true, 702_273.093_5, 8_119_464.145_9),
    (-69.01, -20.0, 19, true, 498_953.947_7, 7_788_518.661_1),
    (15.0, 80.0, 33, false, 500_000.0, 8_881_585.816_0),
];

#[test]
fn utm_agrees_with_proj_to_a_millimetre() {
    for (lon, lat, zone, south, e, n) in UTM {
        let utm = Utm { zone, south };
        let (x, y) = utm.forward(lon, lat);
        assert!(
            (x - e).abs() < 1e-3 && (y - n).abs() < 1e-3,
            "{lon},{lat}: {x} {y}"
        );
        let (lon2, lat2) = utm.inverse(x, y);
        assert!(
            (lon2 - lon).abs() < 1e-8 && (lat2 - lat).abs() < 1e-8,
            "{lon2} {lat2}"
        );
    }
    assert_eq!(
        Utm::of(-72.6, -38.74),
        Utm {
            zone: 18,
            south: true
        }
    );
    assert_eq!(Utm::from_epsg(32718), Some(Utm::of(-72.6, -38.74)));
    assert_eq!(Utm::from_epsg(4326), None);
}

#[test]
fn local_plane_matches_geodesic_distances() {
    // (latitude, metres in 0.1 degree of longitude, of latitude), pyproj.Geod.
    for (lat, east, north) in [
        (-38.74, 8_694.254, 11_101.052),
        (0.0, 11_131.949, 11_057.428),
        (60.0, 5_579.999_6, 11_141.229),
    ] {
        let plane = LocalPlane::new(-72.6, lat);
        let (x, _) = plane.forward(-72.5, lat);
        let (_, top) = plane.forward(-72.6, lat + 0.05);
        let (_, bottom) = plane.forward(-72.6, lat - 0.05);
        assert!((x - east).abs() < 0.05, "{lat}: {x}");
        assert!((top - bottom - north).abs() < 0.05, "{lat}");
        let (lon, back) = plane.inverse(x, 0.0);
        assert!((lon - -72.5).abs() < 1e-9 && back == lat);
    }
}

#[test]
fn glo30_names() {
    assert_eq!(
        glo30_tile(-72.6, -38.74).0,
        "Copernicus_DSM_COG_10_S39_00_W073_00_DEM"
    );
    assert_eq!(
        glo30_tile(6.5, 0.5).0,
        "Copernicus_DSM_COG_10_N00_00_E006_00_DEM"
    );
}

/// An uncompressed little-endian GeoTIFF with one tile; value = column.
fn ramp_tiff(side: u32, origin: (f64, f64), pixel: f64) -> Vec<u8> {
    let entries: u16 = 10;
    let scale_at = 8 + 2 + u32::from(entries) * 12 + 4;
    let tie_at = scale_at + 24;
    let data_at = tie_at + 48;
    let mut out = b"II\x2a\0\x08\0\0\0".to_vec();
    out.extend_from_slice(&entries.to_le_bytes());
    for (tag, kind, count, value) in [
        (256u16, 4u16, 1u32, side),
        (257, 4, 1, side),
        (258, 3, 1, 32),
        (322, 4, 1, side),
        (323, 4, 1, side),
        (324, 4, 1, data_at),
        (325, 4, 1, side * side * 4),
        (339, 3, 1, 3),
        (33550, 12, 3, scale_at),
        (33922, 12, 6, tie_at),
    ] {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&0u32.to_le_bytes());
    for v in [pixel, pixel, 0.0, 0.0, 0.0, 0.0, origin.0, origin.1, 0.0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for _ in 0..side {
        for x in 0..side {
            out.extend_from_slice(&(x as f32).to_le_bytes());
        }
    }
    out
}

#[test]
fn cell_means_of_a_ramp_are_the_value_at_the_cell_centre() {
    let (side, pixel) = (512, 0.000_25);
    let origin = (-72.66, -38.68);
    let cog = Cog::open(MemorySource(ramp_tiff(side, origin, pixel))).unwrap();
    let plane = LocalPlane::new(-72.6, -38.74);
    let grid = Grid {
        plane,
        x0: -3000.0,
        y0: -3000.0,
        dx: 200.0,
        nx: 30,
        ny: 30,
    };
    let means = grid.average(std::slice::from_ref(&cog)).unwrap();
    for j in 0..grid.ny {
        for i in 0..grid.nx {
            let x = grid.x0 + (i as f64 + 0.5) * grid.dx;
            let (lon, _) = plane.inverse(x, 0.0);
            // Pixel column c has its centre at origin + (c + 0.5) pixels.
            let exact = (lon - origin.0) / pixel - 0.5;
            let got = f64::from(means[j * grid.nx + i]);
            // At most half a source pixel from the window edges.
            assert!((got - exact).abs() <= 0.55, "{i},{j}: {got} vs {exact}");
        }
    }
    // Outside the file there is no data, and it says so.
    let away = Grid {
        x0: 50_000.0,
        ..grid
    };
    assert!(away.average(&[cog]).unwrap().iter().all(|v| v.is_nan()));
}
