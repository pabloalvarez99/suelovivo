/** Geometry of the history plot: one value per date with its ±2σ band. */
export interface Curve {
  /** SVG path data, in a box `width` by `height`. */
  line: string;
  band: string;
  /** Height of zero movement, and the value at the top and bottom edges, mm. */
  zero: number;
  limit: number;
}

/**
 * `floor` is each date's 1σ. A date with no margin (the first, zero by
 * construction) or no value gets no band, and a missing value breaks the line.
 */
export function curve(days: number[], values: number[], floor: number[], width: number, height: number): Curve {
  const reach = values.map((v, i) => (Number.isFinite(v) ? Math.abs(v) + 2 * floor[i]! : 0));
  // Symmetric and rounded up to 10 mm, so zero stays in the middle.
  const limit = 10 * Math.max(1, Math.ceil(Math.max(...reach) / 10));
  const span = days[days.length - 1]! - days[0]!;
  const x = (i: number) => (((days[i]! - days[0]!) / span) * width).toFixed(1);
  const y = (v: number) => (height / 2 - (v / limit) * (height / 2)).toFixed(1);

  let line = "";
  let pen = "M";
  let band = "";
  let run: number[] = [];
  const close = () => {
    if (run.length > 1) {
      const upper = run.map((i) => `${x(i)} ${y(values[i]! + 2 * floor[i]!)}`);
      const lower = run.map((i) => `${x(i)} ${y(values[i]! - 2 * floor[i]!)}`).reverse();
      band += `M${[...upper, ...lower].join("L")}Z`;
    }
    run = [];
  };
  values.forEach((v, i) => {
    if (!Number.isFinite(v)) {
      pen = "M";
      close();
      return;
    }
    line += `${pen}${x(i)} ${y(v)}`;
    pen = "L";
    if (floor[i]! > 0) run.push(i);
    else close();
  });
  close();
  return { line, band, zero: height / 2, limit };
}

/**
 * Movement from date `a` to date `b`, mm, with a margin that is at least the
 * two dates' 2σ floors added in quadrature. `undefined` if either is missing.
 */
export function between(values: number[], floor: number[], a: number, b: number) {
  const moved = values[b]! - values[a]!;
  if (!Number.isFinite(moved)) return undefined;
  return { moved, margin: 2 * Math.hypot(floor[a]!, floor[b]!) };
}
