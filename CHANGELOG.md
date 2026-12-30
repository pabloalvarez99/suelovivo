# Changelog

## Unreleased

No version has been released. This is what `main` holds, taken from its history.

### Viewer
- A page that shows a simulated radar pair and a simulated year of dates over invented ground, with millimetres, in Spanish and English. It opens without signal only after it has finished saving itself; with storage blocked it does not.
- A second page that explains how a radar satellite sees ground move, with a still version.
- Hatches ground that cannot be measured, and refuses to draw a real observation that lacks GPS validation and a geologist's review.

### Safety
- Says that it does not predict or warn of collapses, and that seeing no movement does not mean being safe.

### Engine and data
- Sentinel-1 reader, coregistration to geocoding, phase unwrapping and time series, tested against synthetic pairs with known truth.
- Comparisons with [SNAPHU](crates/unwrap/README.md) and [MintPy](crates/timeseries/README.md#against-mintpy), GPS series from NGL and elevation from Copernicus GLO-30. Sources and terms are in `DATA.md`.
