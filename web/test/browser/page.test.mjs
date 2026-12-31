// Drives the built page (dist/) in a headless Chromium over the DevTools protocol.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join } from "node:path";
// A URL path keeps its slashes on every system.
import { normalize } from "node:path/posix";
import { after, before, test } from "node:test";
import { gzipSync } from "node:zlib";

import { TEXT } from "../../src/text.ts";
import { cdp, launch } from "./launch.mjs";

const web = join(import.meta.dirname, "../..");
const dist = join(web, "dist");
const guarded = JSON.parse(readFileSync(join(web, "protected-texts.json"), "utf8"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".wasm": "application/wasm" };

/** The built file a request asks for, if there is one, and its type. */
function find(asked) {
  const path = normalize(decodeURIComponent(new URL(asked, "http://x").pathname));
  const file = join(dist, path === "/" ? "index.html" : path);
  return existsSync(file) ? { file, type: types[extname(file)] ?? "application/octet-stream" } : {};
}

const server = createServer((request, response) => {
  const { file, type } = find(request.url);
  if (!file) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": type }).end(readFileSync(file));
});

/**
 * The same files over a thin line: every answer waits `latency` ms, and all of
 * them share `bytesPerSecond`. Text goes gzipped, as GitHub Pages sends it.
 * Throttling here, not in the browser, also reaches the workers' requests.
 */
function slowServer({ latency, bytesPerSecond }) {
  let sent = 0;
  let free = 0;
  const server = createServer(async (request, response) => {
    const { file, type } = find(request.url);
    await sleep(latency);
    if (!file) return response.writeHead(404).end();
    let body = readFileSync(file);
    const headers = { "content-type": type };
    if (type !== "application/octet-stream") {
      body = gzipSync(body);
      headers["content-encoding"] = "gzip";
    }
    response.writeHead(200, headers);
    for (let i = 0; i < body.length && !response.destroyed; i += 4096) {
      const piece = body.subarray(i, i + 4096);
      free = Math.max(free, performance.now()) + (piece.length / bytesPerSecond) * 1000;
      await sleep(free - performance.now());
      response.write(piece);
      sent += piece.length;
    }
    response.end();
  });
  return { server, sent: () => sent };
}

let url, main;

before(async () => {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
  main = await launch();
});

after(async () => {
  server.close();
  await main?.stop();
});

/** A fresh tab at the given screen size, with a way to run code in it. */
async function open({ width, height, mobile, fontSize = 16, cpu = 1, script = true }, { socket } = main, at = url) {
  const { targetId } = await cdp(socket, "Target.createTarget", { url: "about:blank" });
  const { sessionId } = await cdp(socket, "Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => cdp(socket, method, params, sessionId);
  const thrown = [];
  const hear = ({ data }) => {
    const message = JSON.parse(data);
    if (message.sessionId === sessionId && message.method === "Runtime.exceptionThrown") {
      thrown.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
    }
  };
  socket.addEventListener("message", hear);
  const run = async (code) => {
    const { result, exceptionDetails } = await call("Runtime.evaluate", { expression: code, returnByValue: true });
    assert.ok(!exceptionDetails, exceptionDetails?.exception?.description);
    return result.value;
  };
  const until = async (code, tries = 100) => {
    for (let i = 0; i < tries; i++) {
      if (await run(code)) return;
      await sleep(100);
    }
    assert.fail(`never true: ${code}`);
  };
  await call("Page.enable");
  await call("Runtime.enable");
  await call("Page.setFontSizes", { fontSizes: { standard: fontSize } });
  await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile });
  await call("Emulation.setCPUThrottlingRate", { rate: cpu });
  await call("Emulation.setScriptExecutionDisabled", { value: !script });
  await call("Page.navigate", { url: at });
  await until(script ? 'document.getElementById("key")?.textContent.length > 0' : 'document.readyState === "complete"', 600);
  const speak = async (lang) => {
    if (!(await run(`document.documentElement.lang.startsWith("${lang}")`))) await run('document.getElementById("lang").click()');
  };
  const go = (path) => call("Page.navigate", { url: new URL(path, url).href });
  return { call, run, until, speak, go, thrown, close: () => (socket.removeEventListener("message", hear), cdp(socket, "Target.closeTarget", { targetId })) };
}

/** What is wrong with the element, if anything: seen, and above what it warns about. */
const problem = (selector, anywhere = false, block = "") => `(() => {
  const node = document.querySelector(${JSON.stringify(selector)});
  if (!node) return "is not on the page";
  if (${JSON.stringify(block)} && !node.closest(${JSON.stringify(block)})) return "has left its block";
  if (!node.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return "is hidden";
  const box = node.getBoundingClientRect();
  if (box.width < 40 || box.height < 10) return "has no room to be read";
  if (box.left < 0 || box.right > document.documentElement.clientWidth + 0.5) return "runs off the side";
  const style = getComputedStyle(node);
  if (parseFloat(style.fontSize) < 12) return "is too small";
  // Text in no colour, or in the colour of what is behind it, cannot be read.
  const paint = (css) => css.match(/[\\d.]+/g).map(Number);
  let behind = node;
  while (behind && paint(getComputedStyle(behind).backgroundColor)[3] === 0) behind = behind.parentElement;
  const [ink, ground] = [paint(style.color), paint(getComputedStyle(behind ?? document.documentElement).backgroundColor)];
  const light = (c) => [0, 1, 2].reduce((sum, i) => {
    const v = c[i] / 255;
    return sum + [0.2126, 0.7152, 0.0722][i] * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  }, 0);
  const [lo, hi] = [light(ink), light(ground)].sort((a, b) => a - b);
  if ((ink[3] ?? 1) < 0.9 || (hi + 0.05) / (lo + 0.05) < 4.5) return "lacks contrast";
  for (let n = node; n && n !== document.body; n = n.parentElement) {
    if (getComputedStyle(n).overflow !== "visible" && (n.scrollHeight > n.clientHeight + 1 || n.scrollWidth > n.clientWidth + 1)) return "is cut off";
  }
  for (const what of ${JSON.stringify(anywhere || block ? [] : guarded.warnsAbout)}) {
    const target = document.querySelector(what);
    if (target?.checkVisibility() && box.bottom > target.getBoundingClientRect().top) return "sits below " + what;
  }
  return "";
})()`;

test("the list still covers every kind of protection", () => {
  assert.deepEqual(guarded.texts.map((t) => t.kind).sort(), ["agency", "agency", "agency", "example-first", "limits", "nearby", "season", "short", "simulation", "slow", "sudden", "sudden-example", "unvalidated", "wait-limits", "whom-to-ask"]);
  for (const name of ["SENAPRED", "SERNAGEOMIN"]) assert.ok(guarded.links.some((l) => l.name === name), name);
});

const screens = { phone: { width: 360, height: 740, mobile: true }, desktop: { width: 1280, height: 800, mobile: false } };

// Sentences that the demo data never produces: the page is handed a point outside the radar image and a
// map on which nothing stands, in the answers of its own Worker.
const NOTHING_MEASURED = `{
  const change = (data) => {
    if (data.type === "scene") data.rangeMm = 0;
    if (data.type === "reading") data.reading.height = NaN;
  };
  window.Worker = class extends Worker {
    set onmessage(hear) { super.onmessage = (event) => (change(event.data), hear(event)); }
    addEventListener(type, hear, options) {
      super.addEventListener(type, type === "message" ? (event) => (change(event.data), hear(event)) : hear, options);
    }
  };
}`;

for (const { id, selector, es } of guarded.approved) {
  test(`${id} reaches the reader letter by letter`, async () => {
    const built = selector === "#reading" || selector === "#key";
    const page = await open(screens.phone);
    if (built) {
      await page.call("Page.addScriptToEvaluateOnNewDocument", { source: NOTHING_MEASURED });
      await page.go("?lang=es");
      await page.until('location.search === "?lang=es" && document.readyState === "complete" && document.querySelector("#map.born") !== null', 600);
    }
    await page.speak("es");
    if (built) {
      // The map of two dates in millimetres: a series speaks of a yearly trend instead.
      await page.run('document.getElementById("mode-mm").click()');
      await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
      await page.run(`{
        const map = document.getElementById("map"), box = map.getBoundingClientRect();
        map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
      }`);
      await page.until('/no se sabe/.test(document.getElementById("reading").textContent)');
    }
    const seen = await page.run(`document.querySelector(${JSON.stringify(selector)}).innerText.replace(/\\s+/g, " ")`);
    assert.ok(seen.includes(es), `${selector} reads "${seen}"`);
    assert.equal(await page.run(problem(selector, true)), "");
    await page.close();
  });
}

for (const [screen, size] of Object.entries(screens)) {
  for (const lang of ["es", "en"]) {
    test(`warnings and official links: ${screen}, ${lang}`, async () => {
      const page = await open(size);
      await page.speak(lang);
      const wrong = [];
      for (const example of ["demo", "series"]) {
        await page.run(`document.getElementById("example-${example}").click()`);
        await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
        for (const { selector, kind, anywhere, in: block, ...text } of guarded.texts) {
          const found = await page.run(`document.querySelector(${JSON.stringify(selector)})?.textContent.trim() ?? ""`);
          if (found !== text[lang]) wrong.push(`${example}: ${kind} reads "${found}"`);
          const why = await page.run(problem(selector, anywhere, block));
          if (why) wrong.push(`${example}: ${kind} ${why}`);
        }
        // The guide opens in the reader's language.
        const guide = await page.run(problem(`.order a[href="${TEXT[lang].floodGuideUrl}"]`));
        if (guide) wrong.push(`${example}: SENAPRED's guide ${guide}`);
        for (const { name, href } of guarded.links) {
          const why = await page.run(problem(`#warnings a[href="${href}"]`, false, "#warnings"));
          if (why) wrong.push(`${example}: link to ${name} ${why}`);
        }
      }
      await page.close();
      assert.deepEqual(wrong, []);
    });
  }
}

// A wide font for every text, as some readers have. Twice is harmless. The measure proves the font is
// wide: without it the test would say nothing.
async function widen(page) {
  const alphabet = await page.run(`(() => {
    const style = document.head.appendChild(document.createElement("style"));
    style.textContent = '* { font-family: "DejaVu Sans", Verdana, monospace !important }';
    const probe = document.body.appendChild(document.createElement("span"));
    probe.style.cssText = "position:absolute;white-space:nowrap;font-size:100px";
    probe.textContent = "abcdefghijklmnopqrstuvwxyz";
    const width = probe.offsetWidth;
    probe.remove();
    return width;
  })()`);
  assert.ok(alphabet >= 1400, `no wide font here: the alphabet is ${alphabet} px at 100 px`);
}

// A phone's own font may be narrow enough to hide an overflow that another reader gets.
for (const wideFont of [false, true]) test(`text at 200 % on a 320 px screen needs no sideways scrolling${wideFont ? ", with a wide font" : ""}`, async () => {
  const page = await open({ width: 320, height: 640, mobile: true, fontSize: 32 });
  for (const lang of ["es", "en"]) {
    await page.speak(lang);
    for (const example of ["demo", "series"]) {
      await page.run(`document.getElementById("example-${example}").click()`);
      await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
      await page.run(`{
        const map = document.getElementById("map"), box = map.getBoundingClientRect();
        map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
      }`);
      await page.until('document.getElementById("reading").textContent.includes("mm")');
      if (wideFont) await widen(page);
      const wide = await page.run(`[...document.querySelectorAll("body *")]
        .filter((n) => n.getBoundingClientRect().right > 320.5)
        .map((n) => n.tagName + (n.id ? "#" + n.id : "." + n.getAttribute("class")))`);
      const width = await page.run("document.documentElement.scrollWidth");
      assert.ok(width <= 320, `${lang} ${example}: page is ${width} px wide: ${wide.join(" ")}`);
    }
  }
  await page.close();
});

test("a span of the series is told in words, with its margin", async () => {
  const page = await open(screens.phone);
  await page.speak("es");
  await page.run('document.getElementById("example-series").click()');
  // The engine was told the dates of each point, or the map would paint no rate.
  await page.until('/mm (por año|a year|per year)/.test(document.getElementById("key").textContent)');
  await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
  await page.run(`{
    const map = document.getElementById("map"), box = map.getBoundingClientRect();
    map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
  }`);
  await page.until('document.getElementById("moved").textContent.length > 0');
  const said = () => page.run('document.getElementById("moved").textContent');
  const move = (id, value) =>
    page.run(`{ const n = document.getElementById("${id}"); n.value = "${value}"; n.dispatchEvent(new Event("input")); }`);
  assert.match(await said(), /^Del día 0 al 360, la diferencia medida en este punto es de \d+ mm .*\(margen: al menos ±\d+ mm, y puede ser mayor\)/);
  await move("from", 15);
  await move("to", 16);
  assert.match(await said(), /^Del día 180 al 192, la diferencia medida no supera claramente el margen, que es de al menos ±\d+ mm/);
  await move("to", 15);
  assert.equal(await said(), "Elige dos fechas distintas.");
  await page.close();
});

test("the explainer keeps its warnings and can be read without motion", async () => {
  const page = await open(screens.phone);
  for (const lang of ["es", "en"]) {
    await page.go(`how.html?lang=${lang}`);
    // The previous language's page is still there until this one has loaded.
    await page.until(`location.search === "?lang=${lang}" && document.readyState === "complete"`);
    await page.run("window.scrollTo(0, 0)");
    for (const selector of ["#limits", "#unvalidated", "#official-text", "#official-examples", "#official-after", `a[href="${TEXT[lang].floodGuideUrl}"]`]) {
      assert.equal(await page.run(problem(selector)), "", `${lang} ${selector}`);
    }
    for (const { href } of guarded.links) assert.equal(await page.run(problem(`a[href="${href}"]`)), "", `${lang} ${href}`);
    assert.ok(await page.run("document.documentElement.scrollWidth <= document.documentElement.clientWidth"));
  }
  await page.run('if (!document.getElementById("moving").hidden) document.getElementById("motion").click()');
  assert.ok(await page.run('document.getElementById("stills").checkVisibility() && !document.getElementById("moving").checkVisibility()'));
  await page.close();
});

// The two columns of the map's page squeezed the notice here and pushed the limits off the screen.
test("on a desktop the explainer gives the notice its whole width, and shows the limits without scrolling", async () => {
  const page = await open(screens.desktop);
  for (const lang of ["es", "en"]) {
    await page.go(`how.html?lang=${lang}`);
    await page.until(`location.search === "?lang=${lang}" && document.readyState === "complete"`);
    const { order, main, limits } = await page.run(`({
      order: document.querySelector(".order").getBoundingClientRect().width,
      main: document.querySelector("main").getBoundingClientRect().width,
      limits: document.getElementById("limits").getBoundingClientRect().bottom,
    })`);
    assert.equal(order, main, `${lang}: the notice is ${order} px wide in ${main}`);
    assert.ok(limits <= screens.desktop.height, `${lang}: the limits end at ${limits} px`);
  }
  await page.close();
});

test("on a slow phone and a slow network the map arrives in time, and opens offline afterwards", async () => {
  const net = slowServer({ latency: 400, bytesPerSecond: 50_000 });
  await new Promise((resolve) => net.server.listen(0, "127.0.0.1", resolve));
  const at = `http://127.0.0.1:${net.server.address().port}/`;
  const browser = await launch();
  try {
    const start = performance.now();
    const page = await open({ ...screens.phone, cpu: 6 }, browser, at);
    const seconds = (performance.now() - start) / 1000;
    const first = net.sent();
    await page.until("navigator.serviceWorker.controller !== null", 900);
    const all = net.sent();
    console.log(`# first map in ${seconds.toFixed(1)} s and ${first} bytes; ${all} bytes to work offline`);
    assert.ok(seconds < 15, `${seconds} s to the first map`);
    assert.ok(first < 300_000, `${first} bytes to the first map`);
    // The example on screen is fetched twice here: this server allows no caching.
    assert.ok(all < 1_500_000, `${all} bytes to work offline`);

    net.server.closeAllConnections();
    net.server.close();
    await page.go("");
    await page.until('document.readyState === "complete" && document.getElementById("key").textContent.length > 0', 300);
    await page.run('document.getElementById("example-series").click()');
    await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent', 300);
    await page.go("how.html?lang=en");
    await page.until('document.querySelectorAll("#stills li").length === 4', 300);
  } finally {
    net.server.closeAllConnections();
    net.server.close();
    await browser.stop();
  }
});

/** Every visible run of text whose contrast with what is behind it is under 4.5. */
const faintText = `(() => {
  const paint = (css) => css.match(/[\\d.]+/g).map(Number);
  const light = (c) => [0, 1, 2].reduce((sum, i) => {
    const v = c[i] / 255;
    return sum + [0.2126, 0.7152, 0.0722][i] * (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  }, 0);
  const faint = [];
  let seen = 0;
  for (const node of document.body.querySelectorAll("*")) {
    if (![...node.childNodes].some((c) => c.nodeType === 3 && c.textContent.trim())) continue;
    if (!node.checkVisibility({ opacityProperty: true, visibilityProperty: true })) continue;
    let behind = node;
    while (behind && paint(getComputedStyle(behind).backgroundColor)[3] === 0) behind = behind.parentElement;
    const [lo, hi] = [getComputedStyle(node).color, getComputedStyle(behind ?? document.documentElement).backgroundColor]
      .map((css) => light(paint(css))).sort((a, b) => a - b);
    seen++;
    if ((hi + 0.05) / (lo + 0.05) < 4.5) faint.push(node.textContent.trim().slice(0, 40));
  }
  return { seen, faint };
})()`;

test("every text keeps its contrast, and every control has a name and is reached by Tab", async () => {
  for (const scheme of ["light", "dark"]) {
    for (const [name, path] of [["demo", ""], ["series", ""], ["how", "how.html?lang=es"]]) {
      const where = `${name}, ${scheme}`;
      const page = await open(screens.phone);
      await page.call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });
      if (path) {
        await page.go(path);
        await page.until(`location.search === "?lang=es" && document.readyState === "complete"`);
      } else {
        if (name === "series") await page.run('document.getElementById("example-series").click()');
        await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
        // A reading, so that its text and the history controls are on screen.
        await page.run(`{
          const map = document.getElementById("map"), box = map.getBoundingClientRect();
          map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
        }`);
        await page.until('document.getElementById("reading").textContent.includes("mm")');
      }
      const { seen, faint } = await page.run(faintText);
      assert.ok(seen > 10, `${where}: only ${seen} texts looked at`);
      assert.deepEqual(faint, [], where);

      const { nodes } = await page.call("Accessibility.getFullAXTree");
      const controls = nodes.filter((n) => !n.ignored && n.properties?.some((p) => p.name === "focusable" && p.value.value) && n.role.value !== "RootWebArea");
      assert.ok(controls.length > 3, where);
      assert.deepEqual(controls.filter((n) => !n.name?.value).map((n) => n.role.value), [], `${where}: controls with no name`);

      const all = `[...document.querySelectorAll("a[href], button, input, summary, [tabindex]")].filter((n) => n.checkVisibility())`;
      await page.run(`{ window.scrollTo(0, 0); document.activeElement?.blur(); window.reached = new Set(); window.unmarked = new Set(); }`);
      const count = await page.run(`${all}.length`);
      for (let i = 0; i < count + 2; i++) {
        for (const type of ["keyDown", "keyUp"]) {
          await page.call("Input.dispatchKeyEvent", { type, key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
        }
        await page.run(`{
          const n = document.activeElement;
          if (n && n !== document.body) {
            window.reached.add(n);
            if (getComputedStyle(n).outlineStyle === "none") window.unmarked.add(n.id || n.textContent);
          }
        }`);
      }
      assert.deepEqual(await page.run(`${all}.filter((n) => !window.reached.has(n)).map((n) => n.id || n.textContent)`), [], `${where}: not reached by Tab`);
      assert.deepEqual(await page.run("[...window.unmarked]"), [], `${where}: focus not shown`);
      await page.close();
    }
  }
});

test("the map is read with the arrow keys alone", async () => {
  const page = await open(screens.desktop);
  await page.speak("es");
  await page.run('document.getElementById("map").focus()');
  const read = () => page.run('document.getElementById("reading").textContent');
  const press = async (key, code) => {
    for (const type of ["keyDown", "keyUp"]) await page.call("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code });
  };
  const before = await read();
  await press("ArrowRight", 39);
  await page.until('/mm|no se sabe/.test(document.getElementById("reading").textContent)');
  assert.notEqual(await read(), before);
  await page.close();
});

test("a reading is never shown beside the marker of another point", async () => {
  const page = await open(screens.phone);
  await page.speak("es");
  await page.run('document.getElementById("example-series").click()');
  await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
  // The Worker has every tile by now, so it is what the page asks of it that waits here.
  await page.run(`{
    const send = Worker.prototype.postMessage;
    window.held = [];
    Worker.prototype.postMessage = function (...args) {
      if (args[0].type === "read") window.held.push(() => send.apply(this, args));
      else send.apply(this, args);
    };
  }`);
  const tap = (at) => page.run(`{
    const map = document.getElementById("map"), box = map.getBoundingClientRect();
    map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width * ${at}, clientY: box.top + box.height * ${at} }));
  }`);
  const read = () => page.run('document.getElementById("reading").textContent');
  const arrive = () => page.run("window.held.shift()()");
  await tap(0.5);
  await tap(0.05);
  // The answer for the first point, with the marker already on the second.
  await arrive();
  await sleep(700);
  assert.equal(await read(), "Leyendo este punto…");
  assert.equal(await page.run('document.getElementById("history").hidden'), true, "the curve of the first point stays");
  await arrive();
  await page.until('/mm|no se sabe/.test(document.getElementById("reading").textContent)');
  // A point already read must not keep its text while the next one is on its way.
  await tap(0.95);
  assert.equal(await read(), "Leyendo este punto…");
  await arrive();
  await page.until('/mm|no se sabe/.test(document.getElementById("reading").textContent)');
  await page.close();
});

test("the chosen language is remembered, on both pages", async () => {
  const page = await open(screens.phone);
  const speaks = (lang, how) =>
    page.until(`document.readyState === "complete" && location.pathname.endsWith("how.html") === ${how} && document.documentElement.lang.startsWith("${lang}")`);
  for (const lang of ["en", "es"]) {
    await page.go(`how.html?lang=${lang === "en" ? "es" : "en"}`);
    await page.until(`location.search !== "" && document.readyState === "complete"`);
    await page.run('document.getElementById("lang").click()');
    assert.equal(await page.run("location.search"), "", "the old ?lang= must not outlast the choice");
    await page.go("");
    await speaks(lang, false);
    await page.go("how.html");
    await speaks(lang, true);
  }
  await page.close();
});

test("works with the browser's storage blocked", async () => {
  // The "block all cookies" setting, which also blocks every kind of storage.
  const browser = await launch({ profile: { default_content_setting_values: { cookies: 2 } } });
  try {
    const page = await open(screens.phone, browser);
    const blocked = await page.run("(() => { try { localStorage.length; return false; } catch { return true; } })()");
    assert.ok(blocked, "storage is not blocked: this test would prove nothing");
    for (const example of ["demo", "series"]) {
      await page.run(`document.getElementById("example-${example}").click()`);
      await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
      await page.run(`{
        const map = document.getElementById("map"), box = map.getBoundingClientRect();
        map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
      }`);
      await page.until('document.getElementById("reading").textContent.includes("mm")');
    }
    await sleep(500);
    assert.deepEqual(page.thrown, []);
  } finally {
    await browser.stop();
  }
});

// The order to move away comes first, even though it takes the map off the first screen.
for (const wideFont of [false, true]) test(`on a phone the order comes first, then the purpose, the short warning and the map, and the rest is one tap away${wideFont ? ", with a wide font" : ""}`, async () => {
  const page = await open(screens.phone);
  for (const lang of ["es", "en"]) {
    await page.go(`?lang=${lang}`);
    await page.until(`document.readyState === "complete" && document.documentElement.lang.startsWith("${lang}") && document.querySelector("#map.born") !== null`);
    if (wideFont) await widen(page);
    const box = (id) => page.run(`(({ top, bottom, height }) => ({ top: top + scrollY, bottom: bottom + scrollY, height }))(document.getElementById("${id}").getBoundingClientRect())`);
    const [order, purpose, short, map, reading, warnings] = [await box("official-after"), await box("purpose"), await box("short-text"), await box("map"), await box("reading"), await box("warnings")];
    const screen = await page.run("innerHeight");
    console.log(`# ${lang}${wideFont ? ", wide font" : ""}: the map ends ${Math.round(map.bottom)} px down a screen of ${screen}`);
    assert.ok(order.bottom <= purpose.top && purpose.bottom <= short.top + 1 && short.bottom <= map.top, lang);
    assert.ok(warnings.top >= reading.bottom && warnings.top - reading.bottom < 40, `${lang}: the warnings start ${warnings.top - reading.bottom} px after the reading`);
    // A wide font may need a third line for the short warning; every word stays at its size.
    assert.ok(wideFont || await page.run('(() => { const s = document.getElementById("short-text"); return s.getClientRects().length <= 3; })()'), `${lang}: the short warning takes more than three lines`);
    await page.run('document.querySelector("#short a").click()');
    await page.until('location.hash === "#warnings" && document.getElementById("warnings").getBoundingClientRect().top < innerHeight / 2');
    await page.run("scrollTo(0, 0)");
  }
  await page.close();
});

// The general rule has to be there when the page opens: whole at 100 %, begun for a reader with large text.
test("the first paragraph of the notice is on the first screen, on the map and the explainer", async () => {
  const late = [];
  for (const [width, height] of [[320, 568], [390, 844]]) {
    for (const fontSize of [16, 32]) {
      const page = await open({ width, height, mobile: true, fontSize });
      for (const [name, path] of [["map", ""], ["explainer", "how.html"]]) {
        for (const lang of ["es", "en"]) {
          await page.go(`${path}?lang=${lang}`);
          await page.until(`location.pathname === "/${path}" && location.search === "?lang=${lang}" && document.readyState === "complete" && document.documentElement.lang.startsWith("${lang}")${path ? "" : ' && document.querySelector("#map.born") !== null'}`);
          const at = await page.run(`(() => {
            scrollTo(0, 0);
            const box = (id) => document.getElementById(id).getBoundingClientRect();
            const range = document.createRange(), text = document.getElementById("official-text").firstChild;
            range.setStart(text, 0), range.setEnd(text, 1);
            const parts = ["official-text", "official-examples", "official-after"].map(box);
            const map = document.getElementById("map");
            return {
              starts: Math.round(parts[0].top), firstLine: Math.round(range.getBoundingClientRect().bottom), ends: Math.round(parts[0].bottom),
              all: Math.round(parts.at(-1).bottom), map: map && Math.round(map.getBoundingClientRect().bottom), screen: innerHeight,
              unfolded: parts.every((part, i) => part.height > 0 && (i === 0 || part.top >= parts[i - 1].bottom)) && !document.querySelector(".order details, details .order"),
              bold: Number(getComputedStyle(document.getElementById("official-text")).fontWeight),
            };
          })()`);
          const where = `${width}x${height} ${(fontSize / 16) * 100}% ${name} ${lang}`;
          console.log(`# order, ${where}: starts ${at.starts}, first paragraph ends ${at.ends}, notice ends ${at.all}, screen ${at.screen}${at.map ? `, map ends ${at.map}` : ""}`);
          if ((fontSize === 16 ? at.ends : at.firstLine) > at.screen) late.push(`${where}: ${at.starts} to ${at.ends} of ${at.screen}`);
          assert.ok(at.unfolded && at.bold >= 700, where);
        }
      }
      await page.close();
    }
  }
  assert.deepEqual(late, []);
});

for (const [screen, size] of Object.entries(screens)) {
  test(`without JavaScript the warnings and official links can be read: ${screen}`, async () => {
    const page = await open({ ...size, script: false });
    const wrong = [];
    for (const { selector, kind, es, en } of guarded.texts.filter((t) => t.kind !== "example-first")) {
      const found = await page.run(problem(selector, true));
      if (found) wrong.push(`${kind} ${found}`);
      assert.ok(es && en);
    }
    const more = await page.run(problem('#short [data-t="more"]', true));
    if (more) wrong.push(`the link to the warnings ${more}`);
    assert.equal(await page.run(`getComputedStyle(document.querySelector('#short [data-t="more"]')).textDecorationLine`), "underline");
    const english = await page.run('document.getElementById("warnings-en")?.innerText ?? ""');
    for (const { kind, en } of guarded.texts.filter((t) => ["short", "limits", "season", "sudden", "unvalidated"].includes(t.kind))) {
      if (!english.includes(en)) wrong.push(`${kind} is not there in English`);
    }
    for (const site of ["senapred.cl", "sernageomin.cl"]) {
      assert.ok(await page.run(`[...document.querySelectorAll("#warnings-en a")].some((a) => a.href.includes("${site}") && a.checkVisibility())`), site);
    }
    assert.deepEqual(wrong, []);
    await page.close();
  });
}

// A link that answers "what do I do?" must not land below the order to get to safety. So every link
// inside the site is followed: a destination that talks of cracks, collapses or emergencies begins with it.
test("every link to warnings lands on the order to get to safety", async () => {
  const wrong = [];
  const followed = new Set();
  for (const script of [true, false]) {
    const page = await open({ ...screens.phone, script });
    for (const from of ["", "how.html"]) {
      // Without scripts the language is not chosen by the address.
      for (const lang of script ? ["es", "en"] : ["es"]) {
        const load = async (path) => {
          await page.go("about:blank");
          await page.until('location.href === "about:blank"');
          await page.go(path);
          await page.until(`location.href !== "about:blank" && document.readyState === "complete"${script && path.includes("lang=") ? ` && document.documentElement.lang.startsWith("${lang}")` : ""}`);
        };
        await load(`${from}?lang=${lang}`);
        const links = await page.run(`[...document.querySelectorAll("a[href]")]
          .filter((a) => a.origin === location.origin && a.checkVisibility())
          .map((a) => a.getAttribute("href"))`);
        for (const href of links) {
          const to = new URL(href, new URL(`${from}?lang=${lang}`, url));
          await load(to.pathname.slice(1) + to.search + to.hash);
          const said = await page.run(`(() => {
            const node = location.hash ? document.getElementById(location.hash.slice(1)) : document.querySelector("main");
            return node ? { text: node.innerText.replace(/\\s+/g, " ").trim(), lang: node.closest("[lang]").lang.slice(0, 2) } : null;
          })()`);
          const where = `${script ? "" : "no script, "}${from || "map"} ${lang} -> ${href}`;
          followed.add(where);
          if (!said) wrong.push(`${where}: goes nowhere`);
          else if (/grieta|derrumbe|emergencia|crack|collapse|emergency/i.test(said.text) && !said.text.startsWith(TEXT[said.lang].official)) {
            wrong.push(`${where}: begins "${said.text.slice(0, 60)}"`);
          }
        }
      }
    }
    await page.close();
  }
  console.log(`# links followed: ${[...followed].join("; ")}`);
  assert.ok(followed.size >= 8, `only ${followed.size} links followed`);
  assert.deepEqual(wrong, []);
});
