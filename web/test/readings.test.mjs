// Whatever a point reads, cracks come before the map: a reader who sees new
// ones must not be calmed by "moved away", "still" or "unknown".
import assert from "node:assert/strict";
import { test } from "node:test";
import { compare, readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const CRACKS = {
  es: "Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
  en: "If you see new or widening cracks, believe the cracks, not this map.",
};

const pair = { version: 1, layers: { los: {} }, wavelength_m: 0.0555 };
const rings = { version: 1, layers: {}, wavelength_m: 0.0555 };
const series = { version: 2, days: [0, 90, 180, 270, 360], layers: {} };
const short = { version: 2, days: [0, 90, 180, 270, 348], layers: {} };
const point = (more) => ({ height: 1, coherence: 0.9, ...more });
const noRate = (values) => point({ velocity: NaN, ci95: NaN, series: values });

/** Every branch of a point's reading, by the key of the sentence it must open with. */
const READINGS = [
  ["outside", pair, point({ height: NaN })],
  ["noise", pair, point({ coherence: 0.1 })],
  ["ringsOnly", rings, point({})],
  ["noValue", pair, point({ los: NaN, sigma: 1 })],
  ["toward", pair, point({ los: 12, sigma: 1 })],
  ["away", pair, point({ los: -12, sigma: 1 })],
  ["still", pair, point({ los: 1, sigma: 3 })],
  ["noValue", series, point({ velocity: 7, ci95: 0 })],
  ["noRate", series, noRate([0, 1, 2, 3, 4])],
  ["noRate", series, noRate([NaN, NaN, NaN, NaN, NaN])],
  ["noRateLast", series, noRate([0, 1, 2, 3, NaN])],
  ["noRateShort", short, noRate([0, 1, 2, 3, 4])],
  ["noRateShort", short, noRate([0, 1, 2, 3, NaN])],
  ["towardRate", series, point({ velocity: 12, ci95: 2, series: [0, 1, 2, 3, 4] })],
  ["awayRate", series, point({ velocity: -12, ci95: 2, series: [0, 1, 2, 3, 4] })],
  ["stillRate", series, point({ velocity: 1, ci95: 6, series: [0, 1, 2, 3, 4] })],
];

/** The words of a sentence before its first figure. */
const opening = (sentence) => (typeof sentence === "function" ? sentence("\0", "\0", "\0", "\0") : sentence).split("\0")[0].slice(0, 25);

test("every reading of a point says once, at its end, to believe new cracks over the map", () => {
  const missing = [];
  for (const lang of ["es", "en"]) {
    for (const [key, manifest, reading] of READINGS) {
      const text = readingText(lang, manifest, reading);
      assert.ok(text.startsWith(opening(TEXT[lang][key])), `${lang}: ${key} was not reached: ${text}`);
      if (!text.endsWith(CRACKS[lang]) || text.split(CRACKS[lang]).length !== 2) missing.push(`${lang}: ${key}: ${text}`);
    }
    for (const [key, values, floor] of [["spanUnknown", [0, 0, 40], [0, 0, 0]], ["spanStill", [0, 0, 2], [0, 1.6, 1.6]], ["spanDiff", [0, 0, 40], [0, 1.6, 1.6]], ["spanDiff", [0, 0, -40], [0, 1.6, 1.6]]]) {
      const text = compare(lang, [0, 12, 24], values, floor, 0, 2);
      assert.ok(text.startsWith(opening(TEXT[lang][key])), `${lang}: ${key} was not reached: ${text}`);
      if (!text.endsWith(CRACKS[lang]) || text.split(CRACKS[lang]).length !== 2) missing.push(`${lang}: ${key}: ${text}`);
    }
  }
  assert.deepEqual(missing, []);
});

test("a point with no measurement never reads as still ground", () => {
  const still = { es: /No significa que el suelo esté quieto/, en: /It does not mean the ground is still/ };
  const missing = [];
  let seen = 0;
  for (const lang of ["es", "en"]) {
    for (const [key, manifest, reading] of READINGS.filter(([key]) => /^(outside|noise|no)/.test(key))) {
      const text = readingText(lang, manifest, reading);
      seen++;
      if (!still[lang].test(text)) missing.push(`${lang}: ${key}: ${text}`);
    }
  }
  assert.ok(seen >= 18, `only ${seen} readings seen`);
  assert.deepEqual(missing, []);
});
