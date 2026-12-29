# suelovivo

How much the ground under your city is moving, measured from orbit.

Early development. The viewer works; it currently shows a **simulation**, not a
measurement of any real place: a synthetic radar pair over invented ground,
processed by the same chain a real Sentinel-1 pair would take. No downloaded
image has been processed yet.

## What the viewer shows

- Wrapped phase (rings) over shaded relief, north up, with a scale bar.
- Line-of-sight millimetres with a 2-sigma margin once a scene carries them (phase
  unwrapping is not done yet); otherwise it says so.
- It refuses to draw a real observation that lacks GPS validation and a geologist's review.
- Spanish and English, light and dark, keyboard access, offline after the first visit.
- No accounts, cookies or tracking.

## Run it

Needs stable Rust with the `wasm32-unknown-unknown` target and Node 22.18 or newer.

```sh
cd web
npm ci
npm run dev       # http://127.0.0.1:5173
```

`./ci.sh` runs every check.

## Size against time and memory

Redraw of one map, one thread, `cd web && npm run bench` (AMD Ryzen 7 7700X,
Node 22, filled test layers; a phone will be several times slower, not yet measured):

| grid side | pixels | ms | WebAssembly MiB |
|---:|---:|---:|---:|
| 256 | 65,536 | 2 | 2 |
| 512 | 262,144 | 8 | 6 |
| 1024 | 1,048,576 | 32 | 19 |
| 2048 | 4,194,304 | 122 | 70 |
| 4096 | 16,777,216 | 544 | 274 |

Areas much above 1024 cells a side will need tiles.

## Layout

- `crates/sar`, `crates/synth`: Sentinel-1 reading, and synthetic pairs with known truth.
- `crates/interferometry`, `crates/timeseries`: coregistration to geocoding, and time series.
- `crates/bindings`: scene format, renderer, WebAssembly interface; its
  `demo_scene` example builds the page's scene and fails if the chain does not
  recover the simulated phase.
- `web`: the page. It uses no runtime dependencies.

Data sources and their terms: [DATA.md](DATA.md).

## License

MIT
