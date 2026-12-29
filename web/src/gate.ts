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
} as const;

/** Why the scene must not be shown, or `null` if it may. */
export function refusal(m: Manifest): string | null {
  if (m.version !== 1) return "unknown scene version";
  if (m.kind !== "synthetic" && m.kind !== "observed") return "unknown kind of scene";
  if (m.kind === "observed") {
    // PLAN: nothing observed is published without GPS validation and a geologist.
    if (m.validation !== "gps+geologist") return "observed scene without full validation";
    if (!m.layers.los) return "observed scene without displacement and margin";
    if (m.dates.length !== 2 || !m.attribution.length) return "observed scene without dates or source";
  }
  for (const name of ["phase", "coherence", "height"] as const) {
    if (!m.layers[name]) return `missing layer ${name}`;
  }
  if (!m.layers.los !== !m.layers.sigma) return "displacement and its margin go together";
  const r = m.reference;
  if (m.layers.los && !(r && r.x >= 0 && r.x < m.width && r.y >= 0 && r.y < m.height && r.radius_m > 0)) {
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
