/**
 * What the viewer agrees to draw. A scene it cannot read exactly, or a real
 * measurement that has not been validated, is refused whole.
 */
import type { Manifest } from "./scene";

/** Must match `Layer::dtype` and `Layer::scale` in the Rust crate. */
const ENCODING = {
  phase: ["i16", 0.0001],
  los: ["i16", 0.1],
  sigma: ["u16", 0.1],
  coherence: ["u8", 1 / 254],
  height: ["i16", 1],
  velocity: ["i16", 0.1],
  velocity_ci95: ["u16", 0.1],
  used: ["u8", 1],
  misfit: ["u16", 0.1],
} as const;

/** Must match `MAX_SIDE` and `MAX_DATES` in the Rust bindings. */
const MAX_SIDE = 4096;
const MAX_DATES = 1 << 14;

/**
 * Whether `v` is a whole number from `least` to `most`. WASM takes anything for
 * an integer and cuts it without a word, so nothing gets there unasked.
 */
export function whole(v: unknown, least: number, most: number): boolean {
  return Number.isInteger(v) && (v as number) >= least && (v as number) <= most;
}

/** A finite number above zero: not text, nothing or `NaN`. */
const positive = (v: unknown) => Number.isFinite(v) && (v as number) > 0;

/** Why the scene must not be shown, or `null` if it may. */
export function refusal(m: Manifest): string | null {
  if (m.version !== 1 && m.version !== 2) return "unknown scene version";
  if (m.kind !== "synthetic" && m.kind !== "observed") return "unknown kind of scene";
  if (m.kind === "observed") {
    // PLAN: nothing observed is published without GPS validation and a geologist.
    if (m.validation !== "gps+geologist") return "observed scene without full validation";
    if (!m.layers.los) return "observed scene without displacement and margin";
    if (m.dates.length !== 2 || !m.attribution.length) return "observed scene without dates or source";
  }
  const needed =
    m.version === 1
      ? (["phase", "coherence", "height"] as const)
      : (["coherence", "height", "velocity", "velocity_ci95", "used"] as const);
  for (const name of needed) {
    if (!m.layers[name]) return `missing layer ${name}`;
  }
  if (!whole(m.width, 1, MAX_SIDE) || !whole(m.height, 1, MAX_SIDE)) return "the size of the map is not one this viewer draws";
  if (!positive(m.pixel_m) || !positive(m.wavelength_m)) return "pixel size and wavelength must be numbers above zero";
  // Its tiles are fetched and copied wherever it says it has them.
  if (m.version === 1 && (m.days || m.sigma_date || m.series)) return "a pair of dates carries no series";
  if (m.version === 2) {
    // Real series need their dates and corrections declared; not built yet.
    if (m.kind !== "synthetic") return "observed series are not supported yet";
    if (m.component !== "los") return "unknown direction of movement";
    const { days, sigma_date: floor, series } = m;
    if (!days || !whole(days.length, 3, MAX_DATES) || !days.every((d, i) => Number.isFinite(d) && (i === 0 || d > days[i - 1]!))) {
      return "a series needs three or more increasing dates";
    }
    // Only the first date is exact, being zero by definition: same as `dated` in the Rust crate.
    if (!floor || floor.length !== days.length || !floor.every((s, i) => Number.isFinite(s) && (i === 0 ? s >= 0 : s > 0))) {
      return "every date needs its margin";
    }
    if (!series || series.dtype !== "i16" || series.scale !== 0.1 || !whole(series.tile, 1, MAX_SIDE)) {
      return "the series is not encoded as this viewer reads it";
    }
  }
  if (!m.layers.los !== !m.layers.sigma) return "displacement and its margin go together";
  const r = m.reference;
  const needsReference = Boolean(m.layers.los) || m.version === 2;
  if ((needsReference || r) && !(r && whole(r.x, 0, m.width - 1) && whole(r.y, 0, m.height - 1) && positive(r.radius_m))) {
    return "displacement needs a reference area inside the map";
  }
  for (const [name, layer] of Object.entries(m.layers)) {
    const expected = ENCODING[name as keyof typeof ENCODING] as (typeof ENCODING)[keyof typeof ENCODING] | undefined;
    if (!expected) return `unknown layer ${name}`;
    const [dtype, scale] = expected;
    if (layer.dtype !== dtype || layer.scale !== scale || layer.offset !== 0 || layer.file !== `${name}.${dtype}`) {
      return `layer ${name} is not encoded as this viewer reads it`;
    }
  }
  return null;
}
