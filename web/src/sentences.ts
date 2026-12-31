/**
 * What the page says about one point. No DOM here, so tests can call it.
 *
 * A movement is said only if it exceeds its margin both as stored and as
 * printed, and the margin is printed rounded up. A margin of zero is no
 * reading: nothing measured is that certain.
 */
import { between } from "./curve.ts";
import type { Lang, Manifest, Reading } from "./scene.ts";
import { TEXT } from "./text.ts";

/** Coherence below this is noise; same threshold as the renderer. */
export const MIN_COHERENCE = 0.3;

/** Same as `MIN_RATE_DAYS` in the Rust crate: a shorter history gets no rate. */
export const MIN_RATE_DAYS = 360;
/** Same as `MIN_RATE_DATES` in the Rust crate: fewer dates give no rate. */
export const MIN_RATE_DATES = 5;

export const number = (lang: Lang, v: number, digits = 0) =>
  v.toLocaleString(lang === "es" ? "es-CL" : "en", { maximumFractionDigits: digits, minimumFractionDigits: digits });

/** Movement towards or away from the satellite that makes one full ring. */
export const ringMm = (lang: Lang, manifest: Manifest | undefined) => number(lang, ((manifest?.wavelength_m ?? 0) * 1000) / 2, 1);

/** Whether a movement exceeds its margin as stored and as printed; render.rs draws by the same rule. */
export const stands = (moved: number, margin: number) => Math.abs(moved) > margin && Math.round(Math.abs(moved)) > Math.ceil(margin);

/** A movement beside its margin, both as printed, and whether it may be said. */
function weigh(lang: Lang, moved: number, margin: number) {
  return {
    mm: number(lang, Math.abs(moved)),
    margin: number(lang, Math.ceil(margin)),
    said: stands(moved, margin),
  };
}

/** The reading of a tapped point. Whatever it says, it ends with the word on cracks. */
export function readingText(lang: Lang, manifest: Manifest | undefined, r: Reading): string {
  return `${pointText(lang, manifest, r)} ${TEXT[lang].cracks}`;
}

function pointText(lang: Lang, manifest: Manifest | undefined, r: Reading): string {
  const t = TEXT[lang];
  if (!Number.isFinite(r.height)) return t.outside;
  if (!(r.coherence >= MIN_COHERENCE)) return t.noise;
  if (manifest?.version === 2) return rateText(lang, manifest, r);
  if (manifest && !manifest.layers.los) return t.ringsOnly(ringMm(lang, manifest));
  if (!Number.isFinite(r.los) || !(r.sigma > 0)) return t.noValue;
  const got = weigh(lang, r.los, 2 * r.sigma);
  if (!got.said) return t.still(got.margin);
  return (r.los > 0 ? t.toward : t.away)(got.mm, got.margin);
}

/** The rate of a series, whose margin is already an interval. */
function rateText(lang: Lang, manifest: Manifest, r: Reading): string {
  const t = TEXT[lang];
  if (r.ci95 <= 0) return t.noValue;
  // The history decides first: a finite rate it cannot hold is not a rate.
  const days = manifest.days ?? [];
  const dated = days.filter((_, i) => Number.isFinite(r.series?.[i]));
  if (!dated.length) return t.noRate;
  const last = days[days.length - 1]!;
  const short = dated[dated.length - 1]! - dated[0]! < MIN_RATE_DAYS;
  // No rate either for a point unmeasured on the last date, however long its history.
  const lost = dated[dated.length - 1] !== last;
  if (lost && last - days[0]! >= MIN_RATE_DAYS) return t.noRateLast;
  if (lost) return `${t.noRateShort} ${t.noLast}`;
  if (short) return t.noRateShort;
  if (dated.length < MIN_RATE_DATES) return t.noRate;
  if (!Number.isFinite(r.velocity) || !Number.isFinite(r.ci95)) return t.noRate;
  const got = weigh(lang, r.velocity, r.ci95);
  if (!got.said) return t.stillRate(got.margin);
  return (r.velocity > 0 ? t.towardRate : t.awayRate)(got.mm, got.margin);
}

/**
 * The difference at a point between dates `a` and `b`, in words. Its margin is
 * only a lower bound, so no direction of movement is ever claimed.
 */
export function compare(lang: Lang, days: number[], series: number[], floor: number[], a: number, b: number): string {
  const t = TEXT[lang];
  if (a === b) return t.spanSame;
  const names = [number(lang, days[a]!), number(lang, days[b]!)] as const;
  const got = between(series, floor, a, b);
  if (!got || !(got.margin > 0)) return t.spanUnknown(...names);
  const said = weigh(lang, got.moved, got.margin);
  if (!said.said) return t.spanStill(...names, said.margin);
  return t.spanDiff(...names, said.mm, said.margin);
}

/**
 * The legend of the map. `painted` is the millimetre view, whose colours claim
 * a direction; the rings are the raw phase. A margin of zero is no measurement.
 * A legend of rates always says that it was only tested in simulation.
 */
export function legend(lang: Lang, manifest: Manifest, painted: boolean, isSeries: boolean, rangeMm: number, marginMm: number) {
  const t = TEXT[lang];
  const margin = marginMm > 0 ? number(lang, Math.ceil(marginMm)) : undefined;
  // Rings are drawn also in a scene that carries no margin at all (NaN).
  if (painted ? margin === undefined : marginMm <= 0) return { text: isSeries ? `${t.noRateKey} ${t.onlySim}` : t.noKey, bar: false, faint: false };
  if (!painted) return { text: t.ringsKey(ringMm(lang, manifest), margin), bar: true, faint: false };
  if (!(rangeMm > 0)) return { text: isSeries ? `${t.noTrendStands} ${t.onlySim}` : t.noneStands, bar: false, faint: true };
  const range = number(lang, rangeMm);
  return { text: isSeries ? t.rateKey(range, margin!) : t.mmKey(range, margin), bar: true, faint: true };
}
