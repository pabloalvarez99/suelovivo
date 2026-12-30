import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

test("the 404 page says it in both languages, leads home and to the emergency numbers", () => {
  const page = read("../public/404.html");
  for (const said of [
    "Esta página no existe", "This page does not exist", "En una emergencia llama:", "In an emergency call:",
    '<a href="tel:131">131 ambulancia</a>', '<a href="tel:132">132 Bomberos</a>', '<a href="tel:133">133 Carabineros</a>',
    '<a href="tel:131">131 ambulance</a>', '<a href="tel:132">132 fire brigade</a>', '<a href="tel:133">133 police (Carabineros)</a>',
  ]) assert.ok(page.includes(said), said);
  // Someone in danger reads the numbers before any link, in either language.
  const home = [...page.matchAll(/href="\/suelovivo\/"/g)].map((m) => m.index);
  for (const [i, called] of ["En una emergencia llama:", "In an emergency call:"].entries()) assert.ok(page.indexOf(called) < home[i], called);
  // GitHub Pages serves this file at any depth, so the way home cannot be relative.
  assert.deepEqual([...page.matchAll(/href="(?!tel:)([^"]*)"/g)].map((m) => m[1]), ["/suelovivo/", "/suelovivo/"]);
  assert.doesNotMatch(page, /<script|<link|<img|\ssrc=|url\(|@import|https?:/);
  assert.match(page, /name="viewport" content="width=device-width, initial-scale=1"/);
  assert.doesNotMatch(page, /font(-size)?:\s*[\d.]+px/);
});

test("the offline copy does not keep a missing page", async () => {
  const listeners = {};
  const written = [];
  const keep = async (key) => void written.push(key);
  const cache = { put: keep, add: keep, addAll: keep, match: async () => undefined, keys: async () => [] };
  const caches = { open: async () => cache, match: async () => undefined, keys: async () => [] };
  const location = { origin: "https://example.test" };
  const listen = (type, run) => void (listeners[type] = run);
  const missing = { status: 404, ok: false, clone: () => missing };
  const source = read("../scripts/sw.js").replace("__FILES__", "[]");
  new Function("self", "addEventListener", "caches", "fetch", "location", source)(
    { addEventListener: listen, location }, listen, caches, async () => missing, location);
  let answer;
  const waits = [];
  listeners.fetch({
    request: { method: "GET", url: "https://example.test/suelovivo/nothing", mode: "navigate" },
    respondWith: (a) => { answer = a; },
    waitUntil: (w) => { waits.push(w); },
  });
  assert.equal(await answer, missing);
  await Promise.all(waits);
  assert.deepEqual(written, []);
});
