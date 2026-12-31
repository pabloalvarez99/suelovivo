// A reading of nothing must never calm a reader.
import assert from "node:assert/strict";
import { test } from "node:test";
import { readingText } from "../src/sentences.ts";

const pair = { version: 1, layers: { los: {} }, wavelength_m: 0.0555 };
const rings = { version: 1, layers: {}, wavelength_m: 0.0555 };
const series = { version: 2, days: [0, 90, 180, 270, 360], layers: {} };
const short = { version: 2, days: [0, 90, 180, 270, 348], layers: {} };
const point = (more) => ({ height: 1, coherence: 0.9, ...more });
const noRate = (values) => point({ velocity: NaN, ci95: NaN, series: values });

/** Every branch of a point's reading, by the key of its sentence. */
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
  ["noRate", series, noRate([0, 1, 2, 3, NaN])],
  ["noRate", short, noRate([0, 1, 2, 3, 4])],
  ["noRate", short, noRate([0, 1, 2, 3, NaN])],
  ["towardRate", series, point({ velocity: 12, ci95: 2, series: [0, 1, 2, 3, 4] })],
  ["awayRate", series, point({ velocity: -12, ci95: 2, series: [0, 1, 2, 3, 4] })],
  ["stillRate", series, point({ velocity: 1, ci95: 6, series: [0, 1, 2, 3, 4] })],
];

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
