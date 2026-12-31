// No sentence says the ground moved less than the margin it prints, and no
// reading is never said as stillness.
import assert from "node:assert/strict";
import { test } from "node:test";
import { compare, legend, readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

/** A year of history, measured on every date: what a rate needs to be said. */
const YEAR = [0, 90, 180, 270, 360];

const sentences = (lang, manifest) => (reading) => readingText(lang, manifest, reading);

/** Tries movements around the printed margin, in the 0.1 mm steps scenes store. */
function check(version, printedMargin, reading) {
  for (const lang of ["es", "en"]) {
    const say = sentences(lang, { version, days: YEAR, layers: { los: {} }, wavelength_m: 0.0555 });
    let moved = 0;
    for (let steps = 1; steps <= 300; steps++) {
      const spread = steps * 0.1;
      const edge = printedMargin(spread) * 10;
      for (let v = Math.max(0, edge - 20); v <= edge + 10; v++) {
        for (const value of [v * 0.1, -v * 0.1]) {
          const text = say({ height: 1, coherence: 0.9, series: YEAR, ...reading(value, spread) });
          const said = text.match(/(\d+) mm.*±(\d+) mm/);
          if (!said) continue;
          moved++;
          assert.ok(Number(said[1]) >= Number(said[2]), `${lang}: ${value} with ${spread}: ${text}`);
        }
      }
    }
    assert.ok(moved > 0, `${lang}: no sentence with a movement`);
  }
}

test("a margin of zero is no reading: neither a movement nor stillness", () => {
  for (const lang of ["es", "en"]) {
    for (const [version, reading] of [[1, { los: 0, sigma: 0 }], [1, { los: 7, sigma: 0 }], [2, { velocity: 0, ci95: 0 }], [2, { velocity: 7, ci95: 0 }]]) {
      const say = sentences(lang, { version, layers: { los: {} }, wavelength_m: 0.0555 });
      assert.equal(say({ height: 1, coherence: 0.9, ...reading }), TEXT[lang].noValue);
    }
    assert.equal(compare(lang, [0, 12, 24], [0, 0, 0], [0, 0, 0], 0, 2), TEXT[lang].spanUnknown("0", "24"));
  }
});

test("a movement that is not said is never called smaller than a margin it may exceed", () => {
  // 5.4 mm is above a margin of 4.9, and prints as 5 beside ±5.
  const say = sentences("es", { version: 2, days: YEAR, layers: {}, wavelength_m: 0.0555 });
  assert.equal(say({ height: 1, coherence: 0.9, series: YEAR, velocity: 5.4, ci95: 4.9 }), TEXT.es.stillRate("5"));
});

test("a movement is said only if it exceeds the margin as stored and as printed", () => {
  const say = sentences("es", { version: 2, days: YEAR, layers: {}, wavelength_m: 0.0555 });
  const at = (velocity, ci95) => say({ height: 1, coherence: 0.9, series: YEAR, velocity, ci95 });
  // 3.4 exceeds 3.2 as stored, but prints as 3 beside a margin of 4.
  assert.equal(at(3.4, 3.2), TEXT.es.stillRate("4"));
  // 4.4 prints as 4 beside a margin of 4.
  assert.equal(at(4.4, 3.2), TEXT.es.stillRate("4"));
  assert.equal(at(4.6, 3.2), TEXT.es.towardRate("5", "4"));
  assert.equal(at(-1.2, 0.1), TEXT.es.stillRate("1"));
});

test("two dates: the movement said is never below the margin said", () => {
  check(1, (sigma) => Math.ceil(2 * sigma), (los, sigma) => ({ los, sigma }));
});

test("a series without a rate is never read as a movement: too short, last date unmeasured, or not known", () => {
  const short = [0, 90, 180, 270, 348];
  const all = [0, 1, 2, 3, 4];
  const lost = [0, 1, 2, 3, NaN];
  const late = [NaN, 0, 1, 2, 3];
  for (const lang of ["es", "en"]) {
    const say = (days, series) =>
      sentences(lang, { version: 2, days, layers: {} })({ height: 1, coherence: 0.9, velocity: NaN, ci95: NaN, series });
    assert.equal(say(short, all), TEXT[lang].noRate);
    assert.equal(say(YEAR, all), TEXT[lang].noRate);
    // A whole year whose last date gave no signal: no months are missing.
    assert.equal(say(YEAR, lost), TEXT[lang].noRate);
    assert.equal(say([0, 180, 360, 540, 720], lost), TEXT[lang].noRate);
    // Both at once: a short series that also lost its last date.
    assert.equal(say(short, lost), TEXT[lang].noRate);
    assert.equal(say(YEAR, late), TEXT[lang].noRate);
    assert.equal(say(YEAR, [NaN, NaN, NaN, NaN, NaN]), TEXT[lang].noRate);
  }
});

test("a finite rate is not said of a history too short, of too few dates, or without its last date", () => {
  const point = { height: 1, coherence: 0.9, velocity: 20, ci95: 2 };
  const all = [0, 1, 2, 3, 4];
  const lost = [0, 1, 2, 3, NaN];
  const weeks = [0, 12, 24, 36, 48];
  for (const lang of ["es", "en"]) {
    const t = TEXT[lang];
    const say = (days, series) => sentences(lang, { version: 2, days, layers: {} })({ ...point, series });
    assert.equal(say(weeks, all), t.noRate);
    assert.equal(say([0, 90, 180, 270, 359.9], all), t.noRate);
    assert.equal(say(YEAR, [NaN, 1, 2, 3, 4]), t.noRate);
    // A whole year, but three or four dates of it.
    assert.equal(say([0, 180, 360], [0, 1, 2]), t.noRate);
    assert.equal(say(YEAR, [0, 1, NaN, 3, 4]), t.noRate);
    assert.equal(say(YEAR, lost), t.noRate);
    assert.equal(say(weeks, lost), t.noRate);
    // Nothing says which dates were measured: there is nothing to hold the rate.
    for (const [days, series] of [[undefined, undefined], [YEAR, undefined], [YEAR, [NaN, NaN, NaN, NaN, NaN]]]) {
      assert.equal(say(days, series), t.noRate);
    }
    assert.equal(say(YEAR, all), t.towardRate("20", "2"));
  }
});

test("a series: the rate said is never below the margin said", () => {
  check(2, Math.ceil, (velocity, ci95) => ({ velocity, ci95 }));
});

test("a legend whose margin is zero says there is no measurement and explains no colour", () => {
  const manifest = { version: 2, layers: {}, wavelength_m: 0.0555 };
  for (const lang of ["es", "en"]) {
    const t = TEXT[lang];
    for (const margin of [0, -1]) {
      for (const [painted, isSeries] of [[true, true], [true, false], [false, false]]) {
        assert.deepEqual(legend(lang, manifest, painted, isSeries, 40, margin), { text: t.noValue, bar: false, faint: false });
      }
    }
    assert.equal(legend(lang, manifest, true, true, 40, Number.NaN).text, t.noValue);
    assert.equal(legend(lang, manifest, true, true, 0, 6).text, t.noneStands);
    assert.equal(legend(lang, manifest, true, true, 40, 6).text, t.rateKey("40", "6"));
  }
});
