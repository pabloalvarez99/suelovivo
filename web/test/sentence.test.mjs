// No sentence says the ground moved less than the margin it prints, and no
// reading is never said as stillness.
import assert from "node:assert/strict";
import { test } from "node:test";
import { compare, legend, readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

/** A sentence as a reading says it: followed by the word on cracks. */
const read = (lang, sentence) => `${sentence} ${TEXT[lang].cracks}`;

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
      assert.equal(say({ height: 1, coherence: 0.9, ...reading }), read(lang, TEXT[lang].noValue));
    }
    assert.equal(compare(lang, [0, 12, 24], [0, 0, 0], [0, 0, 0], 0, 2), TEXT[lang].spanUnknown("0", "24"));
  }
});

test("a movement that is not said is never called smaller than a margin it may exceed", () => {
  // 5.4 mm is above a margin of 4.9, and prints as 5 beside ±5.
  const say = sentences("es", { version: 2, days: YEAR, layers: {}, wavelength_m: 0.0555 });
  assert.equal(say({ height: 1, coherence: 0.9, series: YEAR, velocity: 5.4, ci95: 4.9 }), read("es", TEXT.es.stillRate("5")));
  for (const [lang, words] of [["es", "no supera claramente el margen"], ["en", "does not clearly exceed the margin"]]) {
    for (const text of [TEXT[lang].still("5"), TEXT[lang].stillRate("5"), TEXT[lang].spanStill("0", "12", "5")]) {
      assert.ok(text.includes(words), text);
    }
  }
});

test("a movement is said only if it exceeds the margin as stored and as printed", () => {
  const say = sentences("es", { version: 2, days: YEAR, layers: {}, wavelength_m: 0.0555 });
  const at = (velocity, ci95) => say({ height: 1, coherence: 0.9, series: YEAR, velocity, ci95 });
  // 3.4 exceeds 3.2 as stored, but prints as 3 beside a margin of 4.
  assert.equal(at(3.4, 3.2), read("es", TEXT.es.stillRate("4")));
  // 4.4 prints as 4 beside a margin of 4.
  assert.equal(at(4.4, 3.2), read("es", TEXT.es.stillRate("4")));
  assert.equal(at(4.6, 3.2), read("es", TEXT.es.towardRate("5", "4")));
  assert.equal(at(-1.2, 0.1), read("es", TEXT.es.stillRate("1")));
});

test("two dates: the movement said is never below the margin said", () => {
  check(1, (sigma) => Math.ceil(2 * sigma), (los, sigma) => ({ los, sigma }));
});

test("a series without a rate says why: too short, last date unmeasured, or not known", () => {
  const short = [0, 90, 180, 270, 348];
  const all = [0, 1, 2, 3, 4];
  const lost = [0, 1, 2, 3, NaN];
  const late = [NaN, 0, 1, 2, 3];
  for (const lang of ["es", "en"]) {
    const say = (days, series) =>
      sentences(lang, { version: 2, days, layers: {} })({ height: 1, coherence: 0.9, velocity: NaN, ci95: NaN, series });
    assert.equal(say(short, all), read(lang, TEXT[lang].noRateShort));
    assert.equal(say(YEAR, all), read(lang, TEXT[lang].noRate));
    // A whole year whose last date gave no signal: no months are missing.
    assert.equal(say(YEAR, lost), read(lang, TEXT[lang].noRateLast));
    assert.equal(say([0, 180, 360, 540, 720], lost), read(lang, TEXT[lang].noRateLast));
    // Both at once: a short series that also lost its last date.
    assert.equal(say(short, lost), read(lang, `${TEXT[lang].noRateShort} ${TEXT[lang].noLast}`));
    assert.equal(say(YEAR, late), read(lang, TEXT[lang].noRateShort));
    assert.equal(say(YEAR, [NaN, NaN, NaN, NaN, NaN]), read(lang, TEXT[lang].noRate));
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
    assert.equal(say(weeks, all), read(lang, t.noRateShort));
    assert.equal(say([0, 90, 180, 270, 359.9], all), read(lang, t.noRateShort));
    assert.equal(say(YEAR, [NaN, 1, 2, 3, 4]), read(lang, t.noRateShort));
    // A whole year, but three or four dates of it.
    assert.equal(say([0, 180, 360], [0, 1, 2]), read(lang, t.noRate));
    assert.equal(say(YEAR, [0, 1, NaN, 3, 4]), read(lang, t.noRate));
    assert.equal(say(YEAR, lost), read(lang, t.noRateLast));
    assert.equal(say(weeks, lost), read(lang, `${t.noRateShort} ${t.noLast}`));
    // Nothing says which dates were measured: there is nothing to hold the rate.
    for (const [days, series] of [[undefined, undefined], [YEAR, undefined], [YEAR, [NaN, NaN, NaN, NaN, NaN]]]) {
      assert.equal(say(days, series), read(lang, t.noRate));
    }
    assert.equal(say(YEAR, all), read(lang, t.towardRate("20", "2")));
  }
});

test("a series: the rate said is never below the margin said", () => {
  check(2, Math.ceil, (velocity, ci95) => ({ velocity, ci95 }));
});

test("between two dates the margin is a lower bound, so no direction is claimed", () => {
  for (const [lang, atLeast, direction] of [["es", "al menos ±", /se acercó|se alejó/], ["en", "at least ±", /closer|away/]]) {
    // 6 mm over a floor of 5: the full margin could be 6 or more.
    for (const moved of [6, -6, 2]) {
      const text = compare(lang, [0, 12, 24], [0, 0, moved], [0, 1.6, 1.6], 0, 2);
      const floor = compare(lang, [0, 12, 24], [0, 0, moved], [0, 1.6, 1.6], 1, 2);
      for (const said of [text, floor]) {
        assert.ok(said.includes(atLeast), said);
        assert.doesNotMatch(said, direction);
      }
    }
  }
});

test("a legend whose margin is zero says there is no measurement and explains no colour", () => {
  const manifest = { version: 2, layers: {}, wavelength_m: 0.0555 };
  for (const lang of ["es", "en"]) {
    const t = TEXT[lang];
    for (const margin of [0, -1]) {
      for (const [painted, isSeries, text] of [[true, true, `${t.noRateKey} ${t.onlySim}`], [true, false, t.noKey], [false, false, t.noKey]]) {
        assert.deepEqual(legend(lang, manifest, painted, isSeries, 40, margin), { text, bar: false, faint: false });
      }
    }
    assert.equal(legend(lang, manifest, true, true, 40, Number.NaN).text, `${t.noRateKey} ${t.onlySim}`);
    assert.equal(legend(lang, manifest, true, true, 0, 6).text, `${t.noTrendStands} ${t.onlySim}`);
    assert.equal(legend(lang, manifest, true, true, 40, 6).text, t.rateKey("40", "6"));
  }
});
