// The Worker as the page runs it, over a server whose answers this file hands
// out one by one: what is painted, said and plotted comes from one scene.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { readingText } from "../src/sentences.ts";

const wasm = readFileSync(new URL("../public/suelovivo.wasm", import.meta.url));
const DAYS = [0, 90, 180, 270, 360, 450];
const WHOLE = [0, 5, 10, 15, 20, 25];
const LOST = [0, 5, 10, 15, 20, NaN];

/** The files of a series one row high and a point per tile. `velocity` marks the scene. */
function files(histories, velocity = 20) {
  const width = histories.length;
  const layer = (dtype) => ({ dtype, scale: { coherence: 1 / 254 }, offset: 0 });
  const layers = {};
  const found = {};
  for (const [name, dtype, Kind, value, scale] of [
    ["coherence", "u8", Uint8Array, 230, 1 / 254],
    ["height", "i16", Int16Array, 500, 1],
    ["velocity", "i16", Int16Array, velocity * 10, 0.1],
    ["velocity_ci95", "u16", Uint16Array, 20, 0.1],
    ["used", "u8", Uint8Array, DAYS.length, 1],
  ]) {
    layers[name] = { ...layer(dtype), scale, file: `${name}.${dtype}` };
    found[`${name}.${dtype}.gz`] = new Uint8Array(new Kind(width).fill(value).buffer);
  }
  const manifest = {
    version: 2,
    component: "los",
    kind: "synthetic",
    title: { es: "Ejemplo", en: "Example" },
    dates: [],
    attribution: [],
    days: DAYS,
    sigma_date: DAYS.map((_, i) => Math.min(i, 1)),
    series: { dtype: "i16", scale: 0.1, tile: 1 },
    width,
    height: 1,
    pixel_m: 60,
    wavelength_m: 0.0555,
    reference: { x: 0, y: 0, radius_m: 60 },
    layers,
  };
  found["scene.json"] = new TextEncoder().encode(JSON.stringify(manifest));
  histories.forEach((history, x) => {
    const raw = Int16Array.from(history, (v) => (Number.isFinite(v) ? v * 10 : -32768));
    found[`series/${x}_0.i16.gz`] = new Uint8Array(raw.buffer);
  });
  return found;
}

// Compiled on the spot, so that no answer waits on another thread.
const { instantiate } = WebAssembly;
WebAssembly.instantiate = async (source, imports) =>
  source instanceof ArrayBuffer ? { instance: new WebAssembly.Instance(new WebAssembly.Module(source)) } : instantiate(source, imports);

/** Lets the Worker do all it can with what it has. */
const settle = async () => {
  for (let i = 0; i < 3; i++) await new Promise((resolve) => setImmediate(resolve));
};

let workers = 0;

/**
 * A Worker of its own. A request is answered when the test says so, even after
 * it was aborted: its bytes may already be here by then.
 */
async function start() {
  const waiting = [];
  const asked = [];
  const said = [];
  let listen;
  globalThis.addEventListener = (_, listener) => (listen = listener);
  globalThis.postMessage = (message) => said.push(message);
  globalThis.fetch = (url, { signal } = {}) =>
    new Promise((resolve) => {
      const request = { path: new URL(url).pathname.slice(1), signal, resolve };
      asked.push(request);
      waiting.push(request);
    });
  await import(`../src/worker.ts?${++workers}`);
  const scenes = {};
  /** Answers one waiting request with the file as the server has it now, or 404. */
  const answer = async (request) => {
    waiting.splice(waiting.indexOf(request), 1);
    const path = request.path;
    const name = path.slice(path.indexOf("/", path.indexOf("/") + 1) + 1);
    const data = path === "suelovivo.wasm" ? wasm : scenes[path.split("/")[1]]?.[name];
    request.resolve(data ? new Response(data.slice()) : new Response(null, { status: 404 }));
    await settle();
  };
  /** Answers, in order, all that is waiting and passes `which`, until nothing does. */
  const serve = async (which = () => true) => {
    for (let next; (next = waiting.find(which)); ) await answer(next);
  };
  let id = 0;
  const post = async (data) => {
    listen({ data });
    await settle();
  };
  const open = async (name, content) => {
    scenes[name] = content;
    await post({ type: "load", id: ++id, url: `http://x/data/${name}/scene.json`, mode: "mm" });
    return id;
  };
  const read = async (x, of = id) => {
    await post({ type: "read", id: of, x, y: 0 });
    await serve();
    return said.findLast((m) => m.type === "reading" && m.id === of && m.x === x)?.reading;
  };
  return { scenes, waiting, asked, said, open, serve, answer, read, post };
}

/** What the last picture and the reading of point `x` say: a rate, or none. */
async function seen(worker, x, id) {
  const picture = worker.said.findLast((m) => m.type === "pixels" && (id === undefined || m.id === id));
  assert.ok(picture, "no map was drawn");
  const [r, g, b] = new Uint8Array(picture.rgba, 4 * x, 4);
  const reading = await worker.read(x, id);
  assert.ok(reading, "no reading");
  const scene = worker.said.findLast((m) => m.type === "scene");
  const text = readingText("es", scene.manifest, reading);
  return { painted: r !== g || g !== b, said: /^Aquí el suelo se (acerca|aleja) /.test(text), series: reading.series, velocity: reading.velocity };
}

test("the map and the reading of a point come from the one tile that was fetched", async () => {
  const worker = await start();
  await worker.open("a", files([WHOLE, WHOLE]));
  await worker.serve();
  // The server's tile changes between the load and the tap.
  worker.scenes.a = files([LOST, WHOLE]);
  const point = await seen(worker, 0);
  assert.deepEqual([point.painted, point.said, point.series], [true, true, WHOLE]);
  assert.equal(worker.asked.filter((r) => r.path.endsWith("0_0.i16.gz")).length, 1);
});

test("a scene opened again is fetched again", async () => {
  const worker = await start();
  await worker.open("a", files([WHOLE, WHOLE]));
  await worker.serve();
  await worker.read(0);
  await worker.open("a", files([LOST, WHOLE]));
  await worker.serve();
  const point = await seen(worker, 0);
  assert.deepEqual([point.painted, point.said, point.series], [false, false, LOST]);
});

test("a tile side that is not whole is refused before any tile is asked for", async () => {
  const worker = await start();
  const content = files([WHOLE, WHOLE]);
  const manifest = JSON.parse(new TextDecoder().decode(content["scene.json"]));
  manifest.series.tile = 1.25;
  content["scene.json"] = new TextEncoder().encode(JSON.stringify(manifest));
  await worker.open("a", content);
  await worker.serve();
  assert.deepEqual(worker.said.map((m) => m.type), ["refused"]);
  assert.deepEqual(worker.asked.map((r) => r.path), ["suelovivo.wasm", "data/a/scene.json"]);
});

test("a point that is not on the map is not read", async () => {
  const worker = await start();
  await worker.open("a", files([WHOLE, LOST]));
  await worker.serve();
  for (const x of [0.5, -1, 2, Number.NaN, "1"]) {
    const before = worker.said.length;
    await worker.read(x);
    assert.deepEqual(worker.said.slice(before).map((m) => m.type), ["error"], String(x));
  }
  assert.deepEqual((await worker.read(1)).series, LOST);
});

test("a tile of a load that failed cannot write into the next scene", async () => {
  const worker = await start();
  // Point 1 has no file: 404. Point 0 is on its way.
  const broken = files([WHOLE, WHOLE]);
  delete broken["series/1_0.i16.gz"];
  await worker.open("a", broken);
  await worker.serve((r) => !r.path.endsWith("0_0.i16.gz"));
  const late = worker.waiting.find((r) => r.path === "data/a/series/0_0.i16.gz");
  assert.ok(late, "the tile is not on its way");
  assert.equal(worker.said.at(-1).type, "error");

  await worker.open("b", files([LOST, WHOLE]));
  const mine = (r) => r.path.startsWith("data/b/") || r.path === "suelovivo.wasm";
  await worker.serve((r) => mine(r) && !r.path.endsWith("1_0.i16.gz"));
  await worker.answer(late);
  await worker.serve();
  const point = await seen(worker, 0);
  assert.deepEqual([point.painted, point.said, point.series], [false, false, LOST]);
});

test("a load that fails, or is replaced, stops what it had on the way", async () => {
  const histories = Array.from({ length: 20 }, () => WHOLE);
  const series = (r) => r.path.includes("/series/");
  const worker = await start();
  const broken = files(histories);
  delete broken["series/0_0.i16.gz"];
  await worker.open("a", broken);
  await worker.serve((r) => !series(r));
  // A few at a time, not all twenty.
  assert.equal(worker.waiting.length, 6);
  await worker.answer(worker.waiting[0]);
  assert.ok(worker.waiting.every((r) => r.signal.aborted), "not aborted");
  await worker.serve();
  assert.equal(worker.asked.filter(series).length, 6, "more were asked for after it failed");

  await worker.open("b", files(histories));
  await worker.serve((r) => !series(r));
  const old = [...worker.waiting];
  await worker.open("c", files(histories));
  assert.ok(old.length === 6 && old.every((r) => r.signal.aborted), "not aborted");
  await worker.serve();
  assert.equal(worker.asked.filter((r) => series(r) && r.path.startsWith("data/b/")).length, 6);
  assert.deepEqual([...new Set(worker.said.filter((m) => m.type === "scene").map((m) => m.id))], [3]);
});

test("a scene is shown once it is complete, without waiting for the one it replaced", async () => {
  const worker = await start();
  await worker.open("a", files([WHOLE, WHOLE]));
  await worker.open("b", files([LOST, WHOLE]));
  await worker.serve((r) => !r.path.startsWith("data/a/") && !r.path.includes("/series/"));
  assert.deepEqual(worker.said, []);
  await worker.serve((r) => !r.path.startsWith("data/a/"));
  assert.deepEqual(worker.said.map((m) => [m.type, m.id]), [["scene", 2], ["relief", 2], ["pixels", 2]]);
});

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

test("three changes of scene, answered in any order: what is painted and said is the last one", async () => {
  const random = draws(360);
  const shown = { true: 0, false: 0 };
  let overtaken = 0;
  for (let round = 0; round < 400; round++) {
    const worker = await start();
    const scenes = [0, 1, 2].map((n) => {
      // Each scene has its own rate, and its own points with a lost last date.
      const histories = Array.from({ length: 4 }, () => (random() < 0.5 ? LOST : WHOLE));
      const content = files(histories, 20 + n);
      if (random() < 0.5) delete content[`series/${Math.floor(random() * 4)}_0.i16.gz`];
      return { histories, content, velocity: 20 + n, broken: Object.keys(content).length < 10 };
    });
    for (const [n, scene] of scenes.entries()) {
      await worker.open(`s${n}`, scene.content);
      // Some of what is waiting arrives before the next change.
      for (let k = Math.floor(random() * 14); k > 0 && worker.waiting.length; k--) {
        await worker.answer(worker.waiting[Math.floor(random() * worker.waiting.length)]);
      }
    }
    overtaken += worker.waiting.some((r) => !r.path.startsWith("data/s2/") && r.path !== "suelovivo.wasm");
    // In any order, but an abandoned one is often the slowest to arrive.
    while (worker.waiting.length) {
      const fresh = worker.waiting.filter((r) => r.path.startsWith("data/s2/") || r.path === "suelovivo.wasm");
      const from = fresh.length && random() < 0.8 ? fresh : worker.waiting;
      await worker.answer(from[Math.floor(random() * from.length)]);
    }

    const last = scenes[2];
    const where = `round ${round}`;
    const drawn = worker.said.filter((m) => m.id === 3).map((m) => m.type);
    assert.deepEqual(drawn, last.broken ? ["error"] : ["scene", "relief", "pixels"], where);
    shown[!last.broken]++;
    if (last.broken) continue;
    // Nothing of an earlier scene comes after the last one.
    assert.ok(worker.said.slice(worker.said.findIndex((m) => m.id === 3)).every((m) => m.id === 3), where);
    for (const [x, history] of last.histories.entries()) {
      const point = await seen(worker, x, 3);
      const rated = history === WHOLE;
      assert.deepEqual([point.painted, point.said, point.series, point.velocity], [rated, rated, history, last.velocity], `${where}, point ${x}`);
    }
  }
  assert.ok(shown.true > 100 && shown.false > 100 && overtaken > 100, JSON.stringify({ shown, overtaken }));
});
