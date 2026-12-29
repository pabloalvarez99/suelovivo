# suelovivo

How much the ground under your city is moving, measured from orbit.

Early development. The viewer works; it currently shows an **invented** scene,
not a measurement of any real place. Processing of Sentinel-1 data is not done yet.

## What the viewer shows

- Wrapped phase (rings) or line-of-sight displacement in millimetres, over shaded relief.
- At any point, the value with a 2-sigma margin, or a plain statement that it cannot be measured.
- Spanish and English, light and dark, keyboard access, offline after the first visit.
- No accounts, cookies or tracking.

## Run it

Needs stable Rust with the `wasm32-unknown-unknown` target and Node 22.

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

- `crates/bindings`: scene format, renderer, WebAssembly interface, demo scene.
- `web`: the page. It uses no runtime dependencies.
- Other crates under `crates/` are still empty.

Data sources and their terms: [DATA.md](DATA.md).

## License

MIT
