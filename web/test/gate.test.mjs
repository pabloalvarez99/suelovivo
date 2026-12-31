// Feeds the viewer's gate scenes it must refuse, and every scene to be published.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import { between, curve } from "../src/curve.ts";
import { refusal } from "../src/gate.ts";
import { openScene } from "../src/open.ts";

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

// WASM cuts 1.25 to 1, and reads "64", null or NaN as a number, without a word.
const series = () => JSON.parse(readFileSync(new URL("../public/data/series/scene.json", import.meta.url), "utf8"));
const NOT_NUMBERS = ["64", "", null, undefined, true, [64], Number.NaN, Number.POSITIVE_INFINITY];
/** The values of one field that were let through. */
const shown = (values, scene) => values.filter((v) => refusal(scene(v)) === null).map((v) => (typeof v === "string" ? `"${v}"` : String(v)));

test("a tile side that is not a whole number refuses the series whole", () => {
  const s = series();
  const scene = (tile) => ({ ...s, series: { ...s.series, tile } });
  for (const tile of [...NOT_NUMBERS, 1.25, 64.5, 0, -64, 4097]) {
    assert.equal(refusal(scene(tile)), "series.tile is not a whole number from 1 to 4096", String(tile));
  }
  assert.deepEqual([1, 64, 4096].map((v) => refusal(scene(v))), [null, null, null]);
});

test("the sides of the map are whole numbers the engine takes", () => {
  for (const side of ["width", "height"]) {
    const scene = (v) => ({ ...good, reference: { x: 0, y: 0, radius_m: 600 }, [side]: v });
    assert.deepEqual(shown([...NOT_NUMBERS, 260.5, 0, -1, 4097, 2 ** 32 + 260], scene), [], side);
    assert.deepEqual([1, 4096].map((v) => refusal(scene(v))), [null, null], side);
  }
});

test("the reference area is a point of the map, with a radius", () => {
  const rings = { ...good, layers: Object.fromEntries(Object.entries(good.layers).filter(([name]) => name !== "los" && name !== "sigma")) };
  // Its circle is drawn even where no millimetres need it.
  for (const base of [good, rings]) {
    for (const [axis, side] of [["x", "width"], ["y", "height"]]) {
      const scene = (v) => ({ ...base, reference: { ...base.reference, [axis]: v } });
      assert.deepEqual(shown([...NOT_NUMBERS, 1.5, -1, base[side]], scene), [], axis);
      assert.deepEqual([0, base[side] - 1].map((v) => refusal(scene(v))), [null, null], axis);
    }
    const scene = (radius_m) => ({ ...base, reference: { ...base.reference, radius_m } });
    assert.deepEqual(shown([...NOT_NUMBERS, 0, -600], scene), []);
  }
  assert.equal(refusal({ ...rings, reference: null }), null);
});

test("the size of a pixel and the wavelength are positive numbers", () => {
  for (const name of ["pixel_m", "wavelength_m"]) {
    assert.deepEqual(shown([...NOT_NUMBERS, 0, -60], (v) => ({ ...good, [name]: v })), [], name);
  }
});

test("a series has no more dates than the engine takes", () => {
  const s = series();
  const scene = (count) => ({ ...s, days: Array.from({ length: count }, (_, i) => i), sigma_date: Array.from({ length: count }, () => 1) });
  assert.equal(refusal(scene(16384)), null);
  assert.notEqual(refusal(scene(16385)), null);
});

test("a pair carries no series, whose tiles would be read unchecked", () => {
  const { days, sigma_date, series: tiles } = series();
  for (const extra of [{ days }, { sigma_date }, { series: { ...tiles, tile: 1.25 } }]) {
    assert.notEqual(refusal({ ...good, ...extra }), null, Object.keys(extra).join());
  }
});

test("dates and margins that are not lists are refused with their reason", () => {
  const s = series();
  for (const value of ["12345678", 8, {}, { length: 31 }, null]) {
    assert.equal(refusal({ ...s, days: value }), "a series needs three or more increasing dates", JSON.stringify(value));
    assert.equal(refusal({ ...s, sigma_date: value }), "every date needs its margin", JSON.stringify(value));
  }
});

test("a layer named like something every object has is unknown", () => {
  for (const name of ["constructor", "toString", "__proto__"]) {
    const scene = JSON.parse(JSON.stringify(good).replace('"layers":{', `"layers":{"${name}":{},`));
    assert.equal(refusal(scene), `unknown layer ${name}`);
  }
});

/** Every field of `value`, at any depth, as its path. */
const fields = (value, path = []) =>
  value === null || typeof value !== "object" ? [] : Object.entries(value).flatMap(([key, v]) => [[...path, key], ...fields(v, [...path, key])]);

/** `scene` with the field at `path` replaced, or taken out if there is no value. */
function changed(scene, path, ...value) {
  if (!path.length) return value[0];
  const copy = structuredClone(scene);
  const owner = path.slice(0, -1).reduce((o, key) => o[key], copy);
  const key = path.at(-1);
  if (value.length) owner[key] = value[0];
  else delete owner[key];
  return copy;
}

test("no JSON makes the gate throw, and a refused scene downloads nothing", async () => {
  const wasm = readFileSync(new URL("../public/suelovivo.wasm", import.meta.url));
  const fetched = globalThis.fetch;
  let asked;
  let body;
  globalThis.fetch = async (url) => {
    asked.push(url.pathname);
    if (url.pathname.endsWith(".wasm")) return new Response(wasm);
    return url.pathname.endsWith("scene.json") ? new Response(body) : new Response(null, { status: 404 });
  };
  const failures = new Set();
  let refused = 0;
  try {
    // One of each version, and an observation, whose dates and source are read too.
    for (const [name, scene] of [["pair", good], ["series", series()], ["observed", real]]) {
      const paths = fields(scene);
      assert.ok(paths.length > 20, `${name}: ${paths.length} fields walked`);
      for (const path of [[], ...paths]) {
        for (const value of [[null], [], ["12345678"], [8], [[]], [{}], [true]]) {
          const where = `${name} ${path.join(".") || "(scene)"} = ${value.length ? JSON.stringify(value[0]) : "absent"}`;
          const mutated = changed(scene, path, ...value);
          let reason;
          try {
            reason = refusal(mutated);
          } catch (error) {
            failures.add(`${where}: ${error.message}`);
            continue;
          }
          assert.ok(reason === null || (typeof reason === "string" && reason), where);
          // No file holds an absent JSON.
          if (reason === null || mutated === undefined) continue;
          refused++;
          asked = [];
          body = JSON.stringify(mutated);
          assert.deepEqual(await openScene("http://x/data/a/scene.json", new AbortController().signal), { refused: reason }, where);
          assert.deepEqual(asked, ["/suelovivo.wasm", "/data/a/scene.json"], where);
        }
      }
    }
  } finally {
    globalThis.fetch = fetched;
  }
  assert.deepEqual([...failures], []);
  assert.ok(refused > 100, `${refused} refusals`);
});

// A synthetic example with every list filled, so that what is in them is walked too.
const filled = () => ({ ...series(), dates: real.dates, attribution: real.attribution });

test("a title, dates or source the page cannot show refuses the scene, invented or not", () => {
  for (const base of [good, series(), real]) {
    for (const title of [null, undefined, "Suelo", [], {}, { es: "Suelo" }, { es: "Suelo", en: null }, { es: 8, en: "Ground" }]) {
      assert.notEqual(refusal({ ...base, title }), null, `title ${JSON.stringify(title)}`);
    }
    for (const name of ["dates", "attribution"]) {
      for (const value of [null, undefined, "12345678", 8, {}, true, [null, null], [8, 8], [{}, {}]]) {
        assert.notEqual(refusal({ ...base, [name]: value }), null, `${name} ${JSON.stringify(value)}`);
      }
    }
  }
});

/** Every property read from the object or from anything inside it, as `a.b`; list positions are `*`. */
function watched(value, seen, path = "") {
  if (value === null || typeof value !== "object") return value;
  return new Proxy(value, {
    get(target, key) {
      const got = target[key];
      if (typeof key === "symbol" || typeof got === "function") return got;
      const here = `${path}${Array.isArray(target) && /^\d+$/.test(key) ? "*" : key}`;
      seen.add(here);
      return watched(got, seen, `${here}.`);
    },
  });
}

/** `main.ts` running on a page that only keeps what is done to it, with a worker the test speaks for. */
async function viewer() {
  const nodes = new Map();
  const node = (name) => {
    if (!nodes.has(name)) {
      const hears = {};
      nodes.set(name, {
        hears, dataset: {}, style: {}, value: "0", classList: { add() {}, remove() {} },
        setAttribute() {}, scrollIntoView() {},
        addEventListener: (type, hear) => (hears[type] = hear),
      });
    }
    return nodes.get(name);
  };
  const asked = [];
  let answer;
  Object.assign(globalThis, {
    document: { getElementById: node, querySelector: node, querySelectorAll: () => [], documentElement: {}, baseURI: "http://x/" },
    location: { search: "?lang=es", pathname: "/" },
    localStorage: { getItem: () => null, setItem() {} },
    history: { replaceState() {} },
    matchMedia: () => ({ matches: true }),
    Worker: class {
      postMessage(request) { asked.push(request); }
      addEventListener(type, hear) { if (type === "message") answer = hear; }
    },
  });
  // The page imports as its bundler reads it: no extensions, and a style sheet.
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      if (specifier.endsWith(".css")) return { url: "data:text/javascript,", shortCircuit: true };
      return next(/^\.\/[\w-]+$/.test(specifier) ? `${specifier}.ts` : specifier, context);
    },
  });
  await import("../src/main.ts");
  hooks.deregister();
  const click = (id) => node(id).hears.click();
  const last = (type) => asked.findLast((r) => r.type === type);
  let open = "demo";
  /** Everything the page does with one scene: both views, both languages, a point and two dates. */
  return (manifest) => {
    open = open === "demo" ? "series" : "demo";
    click(`example-${open}`);
    const { id } = last("load");
    const say = (message) => answer({ data: { id, ...message } });
    say({ type: "scene", manifest, rangeMm: 40, marginMm: 6 });
    for (const view of ["mode-mm", "mode-rings"]) click(view);
    node("map").hears.keydown({ key: "ArrowRight", preventDefault() {} });
    const { x, y } = last("read");
    const values = manifest.days?.map((_, i) => i);
    say({ type: "reading", x, y, reading: { los: 9, sigma: 1, coherence: 0.9, height: 1, velocity: 9, ci95: 1, series: values } });
    node("from").hears.input();
    click("lang");
    click("lang");
  };
}

test("the page shows whatever the gate accepts, and reads no field the gate does not look at", async () => {
  const show = await viewer();
  const scenes = [["pair", good], ["series", series()], ["filled", filled()], ["observed", real]];
  const unlooked = new Set();
  const failures = new Set();
  let shownScenes = 0;
  for (const [name, scene] of scenes) {
    const looked = new Set();
    assert.equal(refusal(watched(scene, looked)), null, name);
    const read = new Set();
    show(watched(scene, read));
    assert.ok(read.has("title.es") && read.has("title.en"), `${name}: the page was not reached`);
    for (const field of read) if (!looked.has(field)) unlooked.add(`${name}: ${field}`);
    for (const path of fields(scene)) {
      for (const value of [[null], [], ["12345678"], [8], [[]], [[null]], [{}], [true]]) {
        // As a file would bring it: JSON has no holes in its lists.
        const mutated = JSON.parse(JSON.stringify(changed(scene, path, ...value)));
        if (refusal(mutated) !== null) continue;
        shownScenes++;
        try {
          show(mutated);
        } catch (error) {
          failures.add(`${name} ${path.join(".")} = ${value.length ? JSON.stringify(value[0]) : "absent"}: ${error.message}`);
        }
      }
    }
  }
  assert.deepEqual({ unlooked: [...unlooked], failures: [...failures] }, { unlooked: [], failures: [] });
  assert.ok(shownScenes > 100, `${shownScenes} scenes shown`);
});
