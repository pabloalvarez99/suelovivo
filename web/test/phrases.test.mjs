// The invariants of docs/invariants.md that concern the sentences, over
// generated readings.
import assert from "node:assert/strict";
import { test } from "node:test";
import { readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const CASES = Number(process.env.PROPTEST_CASES ?? 2000);
let state = 1;
/** The same draws on every run. */
const uniform = (a, b) => {
  state = (state * 48271) % 2147483647;
  return a + (b - a) * (state / 2147483647);
};
/** What a layer of 0.1 steps keeps of a value, as scene::encode does. */
const stored = (v) => Math.round(Math.fround(v) / 0.1) * 0.1;
/** A margin never comes back narrower, and one that is not above zero is missing. */
const storedMargin = (v) => {
  if (!(v > 0)) return NaN;
  const down = Math.max(Math.floor(Math.fround(v) / 0.1), 1);
  return (Math.fround(down * 0.1) >= Math.fround(v) ? down : down + 1) * 0.1;
};

const series = { version: 2, days: [0, 90, 180, 270, 360], layers: {}, wavelength_m: 0.055 };
const pair = { version: 1, layers: { los: {} }, wavelength_m: 0.055 };
const reading = (over) => ({ height: 500, coherence: 0.8, los: NaN, sigma: NaN, velocity: NaN, ci95: NaN, series: [0, 1, 2, 3, 4], ...over });
const MOVED = { es: /se acerc|se alej/, en: /mm (per year )?(closer|away)/ };
/** The movement and the margin a sentence prints. */
const printed = (said) => said.match(/([\d.,]+) mm.*?±([\d.,]+) mm/).slice(1).map((n) => Number(n.replace(/[.,]/g, "")));

test("a margin a hair above a stored value is kept wider, not narrower", () => {
  // Read back as 5, it let 5.5 mm a year be said as 6 with ±5.
  assert.ok(storedMargin(5.000005) > 5);
  assert.equal(storedMargin(5), 5);
  const said = readingText("es", series, reading({ velocity: 5.5, ci95: storedMargin(5.000005) }));
  assert.ok(!MOVED.es.test(said), said);
});

test("no data is never said as still or moving", () => {
  for (const lang of ["es", "en"]) {
    const t = TEXT[lang];
    const unknown = [t.outside, t.noise, t.noRate, t.noValue].map((s) => `${s} ${t.cracks}`);
    for (const bad of [NaN, Infinity, -Infinity]) {
      for (const over of [{ velocity: bad, ci95: 3 }, { velocity: 1, ci95: bad }, { height: bad, velocity: 9, ci95: 1 }]) {
        const said = readingText(lang, series, reading(over));
        assert.ok(unknown.includes(said), `${JSON.stringify(over)}: ${said}`);
      }
    }
    for (const coherence of [NaN, 0, 0.29]) {
      assert.equal(readingText(lang, series, reading({ coherence, velocity: 9, ci95: 1 })), `${t.noise} ${t.cracks}`);
    }
  }
});

for (const [name, manifest, factor, keys] of [
  ["rate", series, 1, ["velocity", "ci95"]],
  ["two dates", pair, 2, ["los", "sigma"]],
]) {
  test(`${name}: nothing smaller than its margin is stated as movement, and the direction is its sign`, () => {
    let moved = 0;
    for (let n = 0; n < CASES; n++) {
      const lang = n % 2 ? "en" : "es";
      const margin = uniform(0.5, 20);
      // Around the margin, where it matters.
      const value = (uniform(0, 1) < 0.5 ? -1 : 1) * uniform(0, 1.5) * margin;
      const v = stored(value);
      const s = storedMargin(margin / factor);
      const said = readingText(lang, manifest, reading({ [keys[0]]: v, [keys[1]]: s }));
      if (!MOVED[lang].test(said)) continue;
      moved++;
      const [mm, sigma] = printed(said);
      assert.ok(Math.abs(v) > s * factor && mm >= sigma, `value ${v} margin ${s * factor}: ${said}`);
      assert.equal(/se acerc|closer/.test(said.split(".")[0]), value > 0, `direction of ${value}: ${said}`);
    }
    assert.ok(moved > CASES / 20, `only ${moved} movements in ${CASES} readings`);
  });

  test(`${name}: a value of zero is never a movement`, () => {
    for (const margin of [0, 0.04, 0.1, 3]) {
      const said = readingText("es", manifest, reading({ [keys[0]]: 0, [keys[1]]: storedMargin(margin / factor) }));
      assert.ok(!MOVED.es.test(said), `margin ${margin}: ${said}`);
    }
  });
}
