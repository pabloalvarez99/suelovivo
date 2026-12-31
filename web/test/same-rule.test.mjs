// The viewer's own copies of a rule against the Rust crate's, as the page loads
// it, over thousands of cases and every edge: which dates may be shown, and
// that the map paints a point exactly when its sentence says a movement.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { refusal } from "../src/gate.ts";
import { MIN_RATE_DATES, readingText } from "../src/sentences.ts";

const { instance } = await WebAssembly.instantiate(readFileSync(new URL("../public/suelovivo.wasm", import.meta.url)));
const wasm = instance.exports;
const series = JSON.parse(readFileSync(new URL("../public/data/series/scene.json", import.meta.url), "utf8"));
const LAYER = { los: 1, sigma: 2, coherence: 3, height: 4, velocity: 5, ci95: 6 };

/** The same draws on every run (mulberry32). */
function draws(seed) {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let z = Math.imul(state ^ (state >>> 15), 1 | state);
    z = (z + Math.imul(z ^ (z >>> 7), 61 | z)) ^ z;
    return ((z ^ (z >>> 14)) >>> 0) / 4294967296;
  };
}

/** Pointer first: reserving can grow the memory and replace its buffer. */
function copy(pointer, values) {
  assert.ok(pointer);
  new values.constructor(wasm.memory.buffer, pointer, values.length).set(values);
}

function dates(days, sigma) {
  copy(wasm.dates_buffer(0, days.length), Float64Array.from(days));
  copy(wasm.dates_buffer(1, sigma.length), Float64Array.from(sigma));
}

test("the page accepts the dates of a series exactly when the Rust crate does", () => {
  const random = draws(2015);
  const pick = (list) => list[Math.floor(random() * list.length)];
  const seen = { true: 0, false: 0 };
  for (let n = 0; n < 20000; n++) {
    const count = Math.floor(random() * 7);
    let day = pick([0, 0, 12, -5]);
    const days = Array.from({ length: count }, () => {
      const now = day;
      day += random() < 0.05 ? pick([0, -12, NaN, Infinity]) : pick([12, 90, 1e-9]);
      return now;
    });
    const sigma = Array.from({ length: random() < 0.05 ? count + 1 : count }, (_, i) =>
      random() < 0.1 ? pick([0, -0, -1, NaN, Infinity]) : i === 0 ? 0 : pick([1, 6, 5e-324]),
    );
    dates(days, sigma);
    const rust = wasm.dates_accepted() === 1;
    assert.equal(refusal({ ...series, days, sigma_date: sigma }) === null, rust, `${days} | ${sigma}`);
    seen[rust]++;
  }
  assert.ok(seen.true > 2000 && seen.false > 2000, JSON.stringify(seen));
});

/** One row per margin, in stored steps; both signs of every movement near it. */
const MARGINS = 160;
const REACH = 24;
const WIDTH = 2 * (2 * REACH + 1);

/** Gives the engine the dates on which each point of the map was measured. */
function measured(width, height, series) {
  const tile = new Int16Array(width * height * series.length);
  series.forEach((values, date) => tile.set(values.map((v) => (Number.isFinite(v) ? v : -32768)), date * width * height));
  copy(wasm.series_buffer(0, 0, width, height), tile);
  wasm.series_read();
}

/** Draws those points and says of each whether the map colours it and what it reads. */
function points(value, margin, factor, days) {
  assert.equal(wasm.init(WIDTH, MARGINS, 100), 1);
  if (days) dates(days, days.map((_, i) => Math.min(i, 1)));
  const [moved, bounds] = [new Int16Array(WIDTH * MARGINS), new Uint16Array(WIDTH * MARGINS)];
  for (let k = 0; k < moved.length; k++) {
    const [x, row] = [k % WIDTH, Math.floor(k / WIDTH)];
    const size = Math.max(0, factor * row + (x >> 1) - REACH);
    moved[k] = x % 2 ? -size : size;
    // The first row has no margin at all.
    bounds[k] = row || 0xffff;
  }
  copy(wasm.layer_buffer(value), moved);
  copy(wasm.layer_buffer(margin), bounds);
  copy(wasm.layer_buffer(LAYER.coherence), new Uint8Array(moved.length).fill(230));
  copy(wasm.layer_buffer(LAYER.height), new Int16Array(moved.length).fill(500));
  if (days) measured(WIDTH, MARGINS, days.map(() => new Array(moved.length).fill(0)));
  const drawn = wasm.render(1);
  const rgba = new Uint8Array(wasm.memory.buffer, drawn, moved.length * 4);
  return Array.from(moved, (_, k) => {
    // value() reserves nothing, so the picture stays where it was drawn.
    const [r, g, b] = rgba.subarray(4 * k);
    const at = (layer) => wasm.value(layer, k % WIDTH, Math.floor(k / WIDTH));
    return { painted: r !== g || g !== b, moved: at(value), margin: at(margin), coherence: at(LAYER.coherence), height: at(LAYER.height) };
  });
}

/** Whether a sentence states a movement: towards or away. */
const says = (text) => /^Aquí el suelo se (acerca|aleja|acercó|alejó) /.test(text);

test("two dates: the map colours a point exactly when its sentence says a movement", () => {
  const manifest = { version: 1, layers: { los: {} }, wavelength_m: 0.0555 };
  let painted = 0;
  for (const p of points(LAYER.los, LAYER.sigma, 2)) {
    const text = readingText("es", manifest, { ...p, los: p.moved, sigma: p.margin });
    assert.equal(says(text), p.painted, `${p.moved} with ${p.margin}: ${text}`);
    painted += p.painted;
  }
  assert.ok(painted > 2000, `${painted}`);
});

test("a series: the map colours a rate exactly when its sentence says one, and never under a year or five dates", () => {
  const cases = [
    [[0, 90, 180], false],
    [[0, 180, 360], false],
    [[0, 120, 240, 360], false],
    [[0, 12, 24, 36, 48], false],
    [[0, 90, 180, 270, 359.9], false],
    [[0, 90, 180, 270, 360], true],
    [[5, 90, 180, 270, 364.9], false],
    [[5, 90, 180, 270, 365], true],
  ];
  for (const [days, rated] of cases) {
    const manifest = { version: 2, days, layers: {}, wavelength_m: 0.0555 };
    let painted = 0;
    for (const p of points(LAYER.velocity, LAYER.ci95, 1, days)) {
      const text = readingText("es", manifest, { ...p, velocity: p.moved, ci95: p.margin, series: days.map(() => 0) });
      assert.equal(says(text), p.painted, `${days}: ${p.moved} with ${p.margin}: ${text}`);
      painted += p.painted;
    }
    assert.ok(rated ? painted > 2000 : painted === 0, `${days}: ${painted}`);
    assert.equal(wasm.margin_mm() > 0, rated, String(days));
  }
});

// A scene another version wrote may hold a rate its history does not: the map
// gets the same layers and dates as the sentence, gaps and all.
test("the map colours a point exactly when its sentence says a rate, whatever dates it lacks", () => {
  const random = draws(51);
  const seen = { true: 0, false: 0 };
  let fewest = Infinity;
  for (let n = 0; n < 5000; n++) {
    const step = [12, 30, 89.9, 90, 120][Math.floor(random() * 5)];
    const days = Array.from({ length: 3 + Math.floor(random() * 12) }, (_, i) => i * step);
    const lose = random() < 0.5 ? 0.15 : 0.6;
    const values = days.map(() => (random() < lose ? NaN : 1));
    assert.equal(wasm.init(1, 1, 100), 1);
    dates(days, days.map((_, i) => Math.min(i, 1)));
    copy(wasm.layer_buffer(LAYER.velocity), Int16Array.of(200));
    copy(wasm.layer_buffer(LAYER.ci95), Uint16Array.of(20));
    copy(wasm.layer_buffer(LAYER.coherence), Uint8Array.of(230));
    copy(wasm.layer_buffer(LAYER.height), Int16Array.of(500));
    // Before the engine knows the history of a point, it paints no rate.
    assert.equal(wasm.range_mm(), 0);
    measured(1, 1, values.map((v) => [v]));
    const drawn = wasm.render(1);
    const [r, g, b] = new Uint8Array(wasm.memory.buffer, drawn, 4);
    const painted = r !== g || g !== b;
    const text = readingText("es", { version: 2, days, layers: {} }, { height: 1, coherence: 0.9, velocity: 20, ci95: 2, series: values });
    assert.equal(says(text), painted, `${days} | ${values}: ${text}`);
    seen[painted]++;
    if (painted) fewest = Math.min(fewest, values.filter(Number.isFinite).length);
  }
  assert.ok(seen.true > 500 && seen.false > 500, JSON.stringify(seen));
  // The page's copy of the fewest dates is the engine's.
  assert.equal(fewest, MIN_RATE_DATES);
});
