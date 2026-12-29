# terreno

Terrain from public data, without GDAL.

- `terreno-cog` reads cloud-optimized GeoTIFF over HTTP ranges: tiled TIFF and
  BigTIFF, single band, uncompressed or DEFLATE, all three predictors. Only the
  header and the tiles under the requested window are downloaded.
- `terreno-height` averages Copernicus GLO-30 heights onto a metric grid, and
  converts between WGS84 and a local plane or UTM.
- `terreno-tiles` stores a height grid compactly with a known maximum error.

Dependencies: `miniz_oxide` and `libm`. HTTP goes through the system `curl`.

## How it is checked

| What | Against |
| --- | --- |
| Decoding of every sample type, predictor, byte order and BigTIFF | files written by GDAL, pixel values from a formula (`scripts/make_fixtures.py`) |
| A real 3600 × 3600 Copernicus tile and its three overviews | GDAL, bit for bit (`scripts/compare_gdal.py`) |
| UTM | PROJ, to 1 mm |
| Local plane | geodesic distances, to 5 cm in 11 km |
| Area averaging | a ramp whose cell means are known exactly |
| Truncated and corrupted input | must return an error, never panic |

Not supported: LZW and other codecs, striped files, several bands per file.

## Data

Copernicus DEM GLO-30: see [DATA.md](DATA.md).

## License

MIT
