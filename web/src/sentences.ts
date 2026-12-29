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

export const number = (lang: Lang, v: number, digits = 0) =>
  v.toLocaleString(lang === "es" ? "es-CL" : "en", { maximumFractionDigits: digits, minimumFractionDigits: digits });

/** Movement towards or away from the satellite that makes one full ring. */
export const ringMm = (lang: Lang, manifest: Manifest | undefined) => number(lang, ((manifest?.wavelength_m ?? 0) * 1000) / 2, 1);

/** A movement beside its margin, both as printed, and whether it may be said. */
function weigh(lang: Lang, moved: number, margin: number) {
  const bound = Math.ceil(margin);
  return {
    mm: number(lang, Math.abs(moved)),
    margin: number(lang, bound),
    said: Math.abs(moved) > margin && Math.round(Math.abs(moved)) > bound,
  };
}

/** The reading of a tapped point. */
export function readingText(lang: Lang, manifest: Manifest | undefined, r: Reading): string {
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
  if (!Number.isFinite(r.velocity) || !Number.isFinite(r.ci95)) {
    const dated = (manifest.days ?? []).filter((_, i) => Number.isFinite(r.series?.[i]));
    const short = dated.length > 0 && dated[dated.length - 1]! - dated[0]! < MIN_RATE_DAYS;
    return short ? t.noRateShort : t.noRate;
  }
  const got = weigh(lang, r.velocity, r.ci95);
  if (!got.said) return t.stillRate(got.margin);
  return (r.velocity > 0 ? t.towardRate : t.awayRate)(got.mm, got.margin);
}

/** What moved at a point from date `a` to date `b`, in words. */
export function compare(lang: Lang, days: number[], series: number[], floor: number[], a: number, b: number): string {
  const t = TEXT[lang];
  if (a === b) return t.spanSame;
  const names = [number(lang, days[a]!), number(lang, days[b]!)] as const;
  const got = between(series, floor, a, b);
  if (!got || !(got.margin > 0)) return t.spanUnknown(...names);
  const said = weigh(lang, got.moved, got.margin);
  if (!said.said) return t.spanStill(...names, said.margin);
  return (got.moved > 0 ? t.spanToward : t.spanAway)(...names, said.mm, said.margin);
}
