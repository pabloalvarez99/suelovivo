// Feeds the viewer's gate scenes it must refuse, and every scene to be published.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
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
