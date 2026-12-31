//! Minimal C ABI for the viewer's Worker; no binding generator needed.
//! The only `unsafe` is the `no_mangle` export attribute.
#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::render::{Grid, Mode};
use crate::scene::{Layer, dated, decode};

#[derive(Default)]
struct State {
    grid: Grid,
    pixels: Vec<u8>,
    /// The margin of each date of a series.
    sigma_date: Vec<f64>,
    /// One tile of the series on its way in, and where it goes.
    tile: Vec<u8>,
    place: [usize; 4],
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

/// Largest side accepted, so a bad manifest cannot exhaust memory.
const MAX_SIDE: u32 = 4096;

/// Starts a new scene. Returns 0 if the size is refused.
#[unsafe(no_mangle)]
pub extern "C" fn init(width: u32, height: u32, pixel_m: f64) -> u32 {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return 0;
    }
    STATE.with_borrow_mut(|s| {
        *s = State::default();
        s.grid.width = width as usize;
        s.grid.height = height as usize;
        s.grid.pixel_m = pixel_m;
    });
    1
}

/// Reserves room for a layer and returns where to copy its bytes, or null.
#[unsafe(no_mangle)]
pub extern "C" fn layer_buffer(index: u32) -> *mut u8 {
    STATE.with_borrow_mut(|s| {
        let Some(&layer) = Layer::ALL.get(index as usize) else {
            return std::ptr::null_mut();
        };
        let len = s.grid.width * s.grid.height * layer.dtype().bytes();
        let buffer = &mut s.grid.layers[index as usize];
        *buffer = vec![0; len];
        buffer.as_mut_ptr()
    })
}

/// Most dates accepted: a pass every day for decades.
const MAX_DATES: u32 = 1 << 14;

/// Reserves room for the days of a series (0) or for the margin of each of its
/// dates (1) and returns where to copy them, or null.
#[unsafe(no_mangle)]
pub extern "C" fn dates_buffer(which: u32, count: u32) -> *mut f64 {
    STATE.with_borrow_mut(|s| {
        let buffer = match which {
            0 if count <= MAX_DATES => &mut s.grid.days,
            1 if count <= MAX_DATES => &mut s.sigma_date,
            _ => return std::ptr::null_mut(),
        };
        *buffer = vec![0.0; count as usize];
        let pointer = buffer.as_mut_ptr();
        // What was said of each point was said of other dates.
        s.grid.rated.clear();
        pointer
    })
}

/// Reserves room for the tile of the series whose first point is (`x`, `y`),
/// `across` by `down` points, ordered date, row, column as published, and
/// returns where to copy its bytes, or null. The dates come first.
#[unsafe(no_mangle)]
pub extern "C" fn series_buffer(x: u32, y: u32, across: u32, down: u32) -> *mut u8 {
    STATE.with_borrow_mut(|s| {
        let [x, y, across, down] = [x, y, across, down].map(|v| v as usize);
        let inside = |from: usize, side: usize, all: usize| from < all && side <= all - from;
        if s.grid.days.is_empty()
            || !inside(x, across, s.grid.width)
            || !inside(y, down, s.grid.height)
        {
            return std::ptr::null_mut();
        }
        s.place = [x, y, across, down];
        s.tile = vec![0; across * down * s.grid.days.len() * Layer::Los.dtype().bytes()];
        s.tile.as_mut_ptr()
    })
}

/// Tells the map on which dates each point of the tile just copied was
/// measured. Until then, a point of a series has no rate.
#[unsafe(no_mangle)]
pub extern "C" fn series_read() {
    STATE.with_borrow_mut(|s| {
        let tile = std::mem::take(&mut s.tile);
        let [x0, y0, across, down] = s.place;
        for row in 0..down {
            for column in 0..across {
                let at = row * across + column;
                s.grid.history(x0 + column, y0 + row, |date| {
                    decode(Layer::Los, &tile, date * across * down + at).is_some()
                });
            }
        }
    });
}

/// 1 if the dates copied may be shown as a series.
#[unsafe(no_mangle)]
pub extern "C" fn dates_accepted() -> u32 {
    STATE.with_borrow(|s| u32::from(dated(&s.grid.days, &s.sigma_date)))
}

/// Draws mode 0 (rings), 1 (millimetres) or 2 (relief alone) and returns the RGBA pixels.
#[unsafe(no_mangle)]
pub extern "C" fn render(mode: u32) -> *const u8 {
    STATE.with_borrow_mut(|s| {
        let mode = match mode {
            0 => Mode::Rings,
            1 => Mode::Millimetres,
            _ => Mode::Relief,
        };
        s.pixels = s.grid.render(mode);
        s.pixels.as_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn range_mm() -> f64 {
    STATE.with_borrow(|s| s.grid.range_mm())
}

#[unsafe(no_mangle)]
pub extern "C" fn margin_mm() -> f64 {
    STATE.with_borrow(|s| s.grid.margin_mm())
}

/// Value of a layer at a pixel, NaN when missing.
#[unsafe(no_mangle)]
pub extern "C" fn value(index: u32, x: u32, y: u32) -> f64 {
    STATE.with_borrow(|s| {
        Layer::ALL
            .get(index as usize)
            .and_then(|&l| s.grid.value(l, x as usize, y as usize))
            .unwrap_or(f64::NAN)
    })
}
