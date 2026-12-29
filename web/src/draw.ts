/** The 20 second story of how a radar satellite sees the ground move, as SVG. */

export const SECONDS = 20;
/** One moment of each of the four scenes, for the version without motion. */
export const STILLS = [4.9, 9.9, 14.9, 19.9];

export const scene = (t: number) => Math.min(3, Math.floor(t / 5));

const GROUND = 140;
const TARGET = 200;
const clamp = (v: number) => Math.min(1, Math.max(0, v));
const n = (v: number) => v.toFixed(1);

/** The map's cyclic colours: `turns` of pi, positive toward the satellite. */
function cyclic(turns: number): string {
  const a = Math.min(1, Math.abs(turns));
  const zero = [247, 246, 242];
  const side = turns < 0 ? [33, 102, 172] : [178, 62, 24];
  const [from, to, k] = a < 0.5 ? [zero, side, a * 2] : [side, [34, 34, 34], a * 2 - 1];
  return `rgb(${from!.map((v, i) => Math.round(v + (to![i]! - v) * k)).join(",")})`;
}

function wave(x0: number, y0: number, x1: number, y1: number, reach: number, shift: number): string {
  const length = Math.hypot(x1 - x0, y1 - y0);
  const [ux, uy] = [(x1 - x0) / length, (y1 - y0) / length];
  let d = "";
  for (let s = 0; s <= length * reach; s += 2) {
    const off = 6 * Math.sin(2 * Math.PI * (s / 28 - shift));
    d += `${d ? "L" : "M"}${n(x0 + ux * s - uy * off)} ${n(y0 + uy * s + ux * off)}`;
  }
  return d;
}

/** What the radar wrote down: the same wave, `late` half turns behind. */
function record(late: number): string {
  let d = "";
  for (let x = 20; x <= 300; x += 3) d += `${d ? "L" : "M"}${x} ${n(206 + 18 * Math.sin((2 * Math.PI * x) / 70 - Math.PI * late))}`;
  return d;
}

const satellite = (x: number) => `<path class="ink" d="M${n(x - 7)} 20h14v10h-14zM${n(x - 23)} 22h14v6h-14zM${n(x + 9)} 22h14v6h-14z"/>`;

function rings(grown: number): string {
  let out = "";
  for (let r = 112; r > 0; r -= 2) {
    // A bowl two fringes deep, seen from above, wrapped like the radar does.
    const cycles = -2 * grown * Math.exp(-((r / 60) ** 2));
    const wrapped = 2 * (cycles - Math.round(cycles));
    out += `<circle cx="160" cy="120" r="${r}" fill="${cyclic(wrapped)}"/>`;
  }
  return out;
}

/** The picture at second `t`. */
export function frame(t: number): string {
  if (scene(t) === 3) return rings(clamp((t - 15) / 4));
  const sunk = clamp((t - 5) / 4);
  const dip = 16 * sunk;
  let out = `<path class="soil" d="M10 ${GROUND}H${TARGET - 50}Q${TARGET} ${n(GROUND + 2 * dip)} ${TARGET + 50} ${GROUND}H310"/>`;
  if (sunk > 0) out += `<path class="was" d="M${TARGET - 50} ${GROUND}h100"/>`;
  out += `<circle class="ink" cx="${TARGET}" cy="${n(GROUND + dip)}" r="4"/>`;
  if (scene(t) !== 1) {
    const second = scene(t) === 2;
    const local = t - (second ? 10 : 0);
    // It flies in, then its wave goes down to the ground.
    const x = 70 - 60 * (1 - clamp(local));
    out += satellite(x);
    const reach = clamp((local - 1) / 2);
    if (reach > 0) out += `<path class="${second ? "new" : "old"}" d="${wave(x, 34, TARGET, GROUND + dip, reach, local * 1.2)}"/>`;
  }
  if (t >= 3) out += `<path class="old faint" d="${record(0)}"/>`;
  if (t >= 13) out += `<path class="new" d="${record(1)}"/>`;
  return out;
}
