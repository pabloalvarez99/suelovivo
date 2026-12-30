# suelovivo

**In an emergency, if you see a new crack, or at any sign of danger, stop using this page and follow official instructions. If you are in danger or unsure whether you are safe, get to safety immediately. Do not wait for an alert.**

**Ante una emergencia, una grieta nueva o cualquier señal de peligro, deja de usar esta página y sigue las instrucciones de las autoridades. Si hay peligro o dudas de tu seguridad, ponte a resguardo de inmediato, sin esperar una alerta.**

**In an emergency, call: 131 ambulance, 132 fire brigade (Bomberos), 133 police (Carabineros).** GitHub issues are for problems with the page; nobody reads them right away.

**Ante una emergencia, llama: 131 ambulancia, 132 Bomberos, 133 Carabineros.** Los issues de GitHub son para problemas de la página; nadie los lee al momento.

How much the ground under your city is moving, measured from orbit.

Early development. The viewer works; it currently shows a **simulation**, not a
measurement of any real place: a synthetic radar pair over invented ground,
processed by the same chain a real Sentinel-1 pair would take. The viewer shows
no downloaded image yet. [En español](#en-español).

It does not predict collapses or warn of a sudden collapse, and does not say
whether your home is safe: seeing no movement here does not mean you are safe.
In an emergency, if you see a new crack, or at any sign of danger, stop using this page and follow official instructions. If you are in danger or unsure whether you are safe, get to safety immediately. Do not wait for an alert.

## What the viewer shows

- Wrapped phase (rings) over shaded relief, north up, with a scale bar.
- Line-of-sight millimetres with a 2-sigma margin where a scene carries them;
  otherwise it says so.
- It refuses to draw a real observation that lacks GPS validation and a geologist's review.
- Spanish and English, light and dark, keyboard access, offline after the first visit.
- No accounts, cookies or tracking.

## Comparación con SNAPHU

En una sola imagen de ejemplo comparamos nuestro desenrollado con SNAPHU: de
285.053 píxeles que SNAPHU resuelve, comparamos 278.246; 18 difieren en un ciclo
o más; 6.807 no se compararon, casi todos porque aquí salen «no se sabe» (6.752;
los otros 55 quedan en otra zona). Muestra que dos programas coinciden, no que el
suelo se haya movido así. Datos: ASF DAAC HyP3 2024. Contiene datos Copernicus
Sentinel modificados 2020, procesados por ESA. Código: `crates/unwrap`; se repite
con `scripts/unwrap-asf.sh`.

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
- `crates/unwrap`: phase unwrapping.
- `crates/bindings`: scene format, renderer, WebAssembly interface; its
  `demo_scene` example builds the page's scene and fails if the chain does not
  recover the simulated phase.
- `web`: the page. It uses no runtime dependencies.

Data sources and their terms: [DATA.md](DATA.md).

## How to help

[Open an issue](https://github.com/pabloalvarez99/suelovivo/issues/new/choose): the “Peligro / Wrong or dangerous advice” form is for anything that could harm someone. Issues are for problems with the page, not for emergencies. If you write code: [contributing guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).

## En español

**Cuánto se mueve el suelo bajo tu ciudad, medido desde órbita.** En desarrollo
temprano: el visor muestra hoy una **simulación**, no la medición de un lugar
real. No predice derrumbes ni avisa un derrumbe repentino, y no dice si tu casa
es segura: que aquí no se vea movimiento no significa estar a salvo. Ante una emergencia, una grieta nueva o cualquier señal de peligro, deja de usar esta página y sigue las instrucciones de las autoridades. Si hay peligro o dudas de tu seguridad, ponte a resguardo de inmediato, sin esperar una alerta.

[Abre un issue](https://github.com/pabloalvarez99/suelovivo/issues/new/choose): el formulario «Peligro» es para lo que puede dañar a alguien. Los issues son para problemas de la página, no para emergencias. Si programas: [guía para aportar](CONTRIBUTING.md) y [código de conducta](CODE_OF_CONDUCT.md).

## License

Code: [MIT](LICENSE). The [code of conduct](CODE_OF_CONDUCT.md) is adapted from the
Contributor Covenant 2.1, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
