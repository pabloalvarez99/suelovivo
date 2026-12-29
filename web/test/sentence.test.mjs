// No sentence says the ground moved less than the margin it prints.
// Runs readingText and rateText exactly as written in src/main.ts, which
// touches the page on import, so the functions are cut out of its text.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { test } from "node:test";
import { TEXT } from "../src/text.ts";

const main = readFileSync(new URL("../src/main.ts", import.meta.url), "utf8");
const [start, end] = [main.indexOf("const number ="), main.indexOf("function plot(")];
const threshold = main.match(/const MIN_COHERENCE = [\d.]+;/)?.[0];
assert.ok(threshold && start >= 0 && end > start, "src/main.ts changed shape: update this test");
const sentences = new Function(
  "TEXT",
  "lang",
  "manifest",
  `${threshold}\n${stripTypeScriptTypes(main.slice(start, end))}\nreturn readingText;`,
);

/** Tries movements around the printed margin, in the 0.1 mm steps scenes store. */
function check(version, printedMargin, reading) {
  for (const lang of ["es", "en"]) {
    const say = sentences(TEXT, lang, { version, layers: { los: {} }, wavelength_m: 0.0555 });
    let moved = 0;
    for (let steps = 1; steps <= 300; steps++) {
      const spread = steps * 0.1;
      const edge = printedMargin(spread) * 10;
      for (let v = Math.max(0, edge - 20); v <= edge + 10; v++) {
        for (const value of [v * 0.1, -v * 0.1]) {
          const text = say({ height: 1, coherence: 0.9, ...reading(value, spread) });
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

test("no movement and no spread is never said as a movement of 0 ± 0", () => {
  for (const lang of ["es", "en"]) {
    for (const [version, reading] of [[1, { los: 0, sigma: 0 }], [2, { velocity: 0, ci95: 0 }]]) {
      const say = sentences(TEXT, lang, { version, layers: { los: {} }, wavelength_m: 0.0555 });
      const text = say({ height: 1, coherence: 0.9, ...reading });
      assert.equal(text, version === 1 ? TEXT[lang].still("1") : TEXT[lang].stillRate("1"));
    }
  }
});

test("two dates: the movement said is never below the margin said", () => {
  check(1, (sigma) => Math.ceil(2 * sigma), (los, sigma) => ({ los, sigma }));
});

test("a series without a rate says months are missing only under a year of history", () => {
  for (const lang of ["es", "en"]) {
    const say = (days, series) =>
      sentences(TEXT, lang, { version: 2, days, layers: {} })({ height: 1, coherence: 0.9, velocity: NaN, ci95: NaN, series });
    assert.equal(say([0, 180, 348], [0, 1, 2]), TEXT[lang].noRateShort);
    assert.equal(say([0, 180, 360], [0, 1, 2]), TEXT[lang].noRate);
    assert.equal(say([0, 180, 360], [0, 1, NaN]), TEXT[lang].noRateShort);
    assert.equal(say([0, 180, 360], [NaN, NaN, NaN]), TEXT[lang].noRate);
  }
});

test("a series: the rate said is never below the margin said", () => {
  check(2, Math.ceil, (velocity, ci95) => ({ velocity, ci95 }));
});
