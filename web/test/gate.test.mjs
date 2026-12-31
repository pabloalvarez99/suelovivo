// Feeds the viewer's gate scenes it must refuse, and every scene to be published.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { between, curve } from "../src/curve.ts";
import { refusal } from "../src/gate.ts";

const data = new URL("../public/data/", import.meta.url);
const published = readdirSync(data).map((name) => JSON.parse(readFileSync(new URL(`${name}/scene.json`, data))));
const good = published[0];
const margins = {
  los: { file: "los.i16", dtype: "i16", scale: 0.1, offset: 0 },
  sigma: { file: "sigma.u16", dtype: "u16", scale: 0.1, offset: 0 },
};
const real = {
  ...good,
  layers: { ...good.layers, ...margins },
  reference: { x: 1, y: 1, radius_m: 600 },
  kind: "observed",
  validation: "gps+geologist",
  dates: ["2015-08-24T10:00:00Z", "2015-09-17T10:00:00Z"],
  attribution: ["Contains modified Copernicus Sentinel data 2015"],
};

test("every scene in public/data may be shown", () => {
  assert.ok(published.length > 0);
  for (const scene of published) assert.equal(refusal(scene), null);
});

test("a fully validated observation may be shown", () => assert.equal(refusal(real), null));

test("unvalidated or unsourced observations are refused", () => {
  for (const change of [{ validation: "none" }, { validation: "gps" }, { dates: [] }, { attribution: [] }]) {
    assert.notEqual(refusal({ ...real, ...change }), null, JSON.stringify(change));
  }
  assert.notEqual(refusal({ ...good, kind: "measured" }), null);
  // Millimetres relative to nowhere.
  assert.notEqual(refusal({ ...real, reference: null }), null);
  // Rings alone carry no margin.
  const { los: _l, sigma: _s, ...rings } = real.layers;
  assert.notEqual(refusal({ ...real, layers: rings }), null);
});

test("a scene encoded differently is refused, not misread", () => {
  for (const change of [{ scale: 0.001 }, { dtype: "u8" }, { offset: 1 }, { file: "../x" }]) {
    const layers = { ...good.layers, phase: { ...good.layers.phase, ...change } };
    assert.notEqual(refusal({ ...good, layers }), null, JSON.stringify(change));
  }
  const { height: _, ...without } = good.layers;
  assert.notEqual(refusal({ ...good, layers: without }), null);
});

test("draws the history with a band only where there is a margin", () => {
  const c = curve([0, 10, 20, 30], [0, 5, Number.NaN, 8], [0, 1, 1, 1], 300, 120);
  assert.equal(c.limit, 10);
  assert.equal(c.line, "M0.0 60.0L100.0 30.0M300.0 12.0");
  // Lone dates have no area to shade; the first has no margin at all.
  assert.equal(c.band, "");
  const full = curve([0, 10, 20], [0, 5, 8], [0, 1, 1], 300, 120);
  assert.equal(full.band, "M150.0 18.0L300.0 0.0L300.0 24.0L150.0 42.0Z");
});

test("refuses a series it cannot read or that is not simulated", () => {
  const series = JSON.parse(readFileSync(new URL("../public/data/series/scene.json", import.meta.url), "utf8"));
  assert.equal(refusal(series), null);
  assert.notEqual(refusal({ ...series, days: series.days.slice(0, 2) }), null);
  assert.notEqual(refusal({ ...series, sigma_date: undefined }), null);
  assert.notEqual(refusal({ ...series, component: "up" }), null);
  assert.notEqual(refusal({ ...series, reference: null }), null);
  const real = { kind: "observed", validation: "gps+geologist", dates: ["a", "b"], attribution: ["x"] };
  assert.notEqual(refusal({ ...series, ...real }), null);
});

test("only the first date of a series may have a margin of zero", () => {
  const series = JSON.parse(readFileSync(new URL("../public/data/series/scene.json", import.meta.url), "utf8"));
  const days = [0, 90, 180, 270, 360];
  assert.equal(refusal({ ...series, days, sigma_date: [0, 1, 1, 1, 1] }), null);
  for (const sigma_date of [[0, 1, 1, 1, 0], [0, 0, 1, 1, 1], [0, 1, 1, 1, -1], [-1, 1, 1, 1, 1]]) {
    assert.notEqual(refusal({ ...series, days, sigma_date }), null, String(sigma_date));
  }
});

test("the change between two dates carries the margin of both", () => {
  const values = [0, 3, Number.NaN, -9];
  const floor = [0, 3, 3, 4];
  assert.deepEqual(between(values, floor, 0, 1), { moved: 3, margin: 6 });
  assert.deepEqual(between(values, floor, 1, 3), { moved: -12, margin: 10 });
  assert.equal(between(values, floor, 1, 2), undefined);
});
