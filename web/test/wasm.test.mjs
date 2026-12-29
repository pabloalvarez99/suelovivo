// Checks the published WASM and demo scene, exactly as the Worker loads them.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { gunzipSync } from "node:zlib";

const read = (path) => readFileSync(new URL(`../public/${path}`, import.meta.url));
const manifest = JSON.parse(read("data/demo/scene.json"));
const { instance } = await WebAssembly.instantiate(read("suelovivo.wasm"));
const wasm = instance.exports;
const order = ["phase", "los", "sigma", "coherence", "height"];
const size = manifest.width * manifest.height;

assert.equal(wasm.init(manifest.width, manifest.height, manifest.pixel_m), 1);
for (const [index, name] of order.entries()) {
  const layer = manifest.layers[name];
  if (!layer) continue;
  const bytes = gunzipSync(read(`data/demo/${layer.file}.gz`));
  const pointer = wasm.layer_buffer(index);
  new Uint8Array(wasm.memory.buffer, pointer, bytes.length).set(bytes);
}

test("the demo says it is invented and claims no validation", () => {
  assert.equal(manifest.kind, "synthetic");
  assert.equal(manifest.validation, "none");
});

// Accuracy and margin are asserted where the scene is built (demo_scene.rs).
test("millimetres agree with the rings and carry a margin", () => {
  const k = (4 * Math.PI) / (manifest.wavelength_m * 1000);
  const { x: rx, y: ry } = manifest.reference;
  const offset = wasm.value(0, rx, ry) + k * wasm.value(1, rx, ry);
  let checked = 0;
  for (let y = 0; y < manifest.height; y += 5) {
    for (let x = 0; x < manifest.width; x += 5) {
      const turns = (wasm.value(0, x, y) + k * wasm.value(1, x, y) - offset) / (2 * Math.PI);
      if (Number.isNaN(turns)) continue;
      // Rounding: 0.05 mm of displacement is 0.012 rad.
      assert.ok(Math.abs(turns - Math.round(turns)) * 2 * Math.PI < 0.03, `${x},${y}`);
      assert.ok(wasm.value(2, x, y) >= 4, "margin below the atmosphere alone");
      checked++;
    }
  }
  assert.ok(checked > 500);
  assert.ok(Math.abs(wasm.value(1, rx, ry)) < 8, "the reference area reads about zero");
});

test("draws the footprint opaque and leaves the outside transparent", () => {
  // Pointer first: rendering can grow the memory and replace its buffer.
  const pointer = wasm.render(0);
  const rgba = new Uint8Array(wasm.memory.buffer, pointer, size * 4);
  let opaque = 0;
  for (let i = 0; i < size; i++) {
    const inside = !Number.isNaN(wasm.value(4, i % manifest.width, Math.floor(i / manifest.width)));
    assert.equal(rgba[4 * i + 3], inside ? 255 : 0, `${i}`);
    opaque += inside;
  }
  assert.ok(opaque > size / 2);
});

test("out of range and bad sizes are refused", () => {
  assert.ok(Number.isNaN(wasm.value(1, manifest.width, 0)));
  assert.ok(Number.isNaN(wasm.value(9, 0, 0)));
  assert.equal(wasm.init(0, 5, 100), 0);
  assert.equal(wasm.init(100000, 5, 100), 0);
});

// PLAN: nothing observed is published without GPS validation and a geologist.
test("nothing observed is published without full validation", () => {
  assert.ok(manifest.kind === "synthetic" || manifest.validation === "gps+geologist");
});
