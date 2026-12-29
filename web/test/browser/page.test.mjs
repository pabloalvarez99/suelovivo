// Drives the built page (dist/) in a headless Chromium over the DevTools protocol.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, normalize } from "node:path";
import { after, before, test } from "node:test";

const web = join(import.meta.dirname, "../..");
const dist = join(web, "dist");
const guarded = JSON.parse(readFileSync(join(web, "protected-texts.json"), "utf8"));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".json": "application/json", ".wasm": "application/wasm" };

const server = createServer((request, response) => {
  const path = normalize(decodeURIComponent(new URL(request.url, "http://x").pathname));
  const file = join(dist, path === "/" ? "index.html" : path);
  if (!existsSync(file)) return response.writeHead(404).end();
  response.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" });
  response.end(readFileSync(file));
});

let url, binary, main;
let next = 0;
const waiting = new Map();

function cdp(socket, method, params = {}, sessionId) {
  const id = ++next;
  socket.send(JSON.stringify({ id, method, params, sessionId }));
  return new Promise((resolve, reject) => waiting.set(id, { resolve, reject }));
}

/** Starts a browser on a new profile, with `preferences` already set. */
async function launch(preferences) {
  const profile = mkdtempSync(join(tmpdir(), "suelovivo-"));
  if (preferences) {
    mkdirSync(join(profile, "Default"));
    writeFileSync(join(profile, "Default", "Preferences"), JSON.stringify(preferences));
  }
  const flags = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run"];
  if (process.env.CI) flags.push("--no-sandbox");
  // Its own process group, so that the helper processes die with it.
  const chrome = spawn(binary, [...flags, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], detached: true });
  const endpoint = await new Promise((resolve, reject) => {
    let log = "";
    chrome.stderr.on("data", (chunk) => {
      log += chunk;
      const found = log.match(/DevTools listening on (\S+)/);
      if (found) resolve(found[1]);
    });
    chrome.on("exit", () => reject(new Error(`Chromium exited: ${log}`)));
  });
  const socket = new WebSocket(endpoint);
  await new Promise((resolve) => socket.addEventListener("open", resolve));
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    const call = waiting.get(message.id);
    if (!call) return;
    waiting.delete(message.id);
    if (message.error) call.reject(new Error(message.error.message));
    else call.resolve(message.result);
  });
  const stop = async () => {
    socket.close();
    const gone = new Promise((resolve) => chrome.on("exit", resolve));
    process.kill(-chrome.pid);
    await gone;
    rmSync(profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
  };
  return { socket, stop };
}

before(async () => {
  binary = [process.env.CHROME, "/usr/bin/chromium", "/usr/bin/google-chrome", "/usr/bin/chromium-browser"]
    .find((path) => path && existsSync(path));
  assert.ok(binary, "no Chromium or Chrome found: set CHROME to its path");
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  url = `http://127.0.0.1:${server.address().port}/`;
  main = await launch();
});

after(async () => {
  server.close();
  await main?.stop();
});

/** A fresh tab at the given screen size, with a way to run code in it. */
async function open({ width, height, mobile, fontSize = 16 }, { socket } = main) {
  const { targetId } = await cdp(socket, "Target.createTarget", { url: "about:blank" });
  const { sessionId } = await cdp(socket, "Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => cdp(socket, method, params, sessionId);
  const thrown = [];
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.sessionId === sessionId && message.method === "Runtime.exceptionThrown") {
      thrown.push(message.params.exceptionDetails.exception?.description ?? message.params.exceptionDetails.text);
    }
  });
  const run = async (code) => {
    const { result, exceptionDetails } = await call("Runtime.evaluate", { expression: code, returnByValue: true });
    assert.ok(!exceptionDetails, exceptionDetails?.exception?.description);
    return result.value;
  };
  const until = async (code) => {
    for (let i = 0; i < 100; i++) {
      if (await run(code)) return;
      await sleep(100);
    }
    assert.fail(`never true: ${code}`);
  };
  await call("Page.enable");
  await call("Runtime.enable");
  await call("Page.setFontSizes", { fontSizes: { standard: fontSize } });
  await call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile });
  await call("Page.navigate", { url });
  await until('document.getElementById("key")?.textContent.length > 0');
  const speak = async (lang) => {
    if (!(await run(`document.documentElement.lang.startsWith("${lang}")`))) await run('document.getElementById("lang").click()');
  };
  const go = (path) => call("Page.navigate", { url: new URL(path, url).href });
  return { run, until, speak, go, thrown, close: () => cdp(socket, "Target.closeTarget", { targetId }) };
}

/** What is wrong with the element, if anything: seen, and above what it warns about. */
const problem = (selector) => `(() => {
  const node = document.querySelector(${JSON.stringify(selector)});
  if (!node) return "is not on the page";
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
  for (const what of ${JSON.stringify(guarded.warnsAbout)}) {
    const target = document.querySelector(what);
    if (target?.checkVisibility() && box.bottom > target.getBoundingClientRect().top) return "sits below " + what;
  }
  return "";
})()`;

test("the list still covers every kind of protection", () => {
  assert.deepEqual(guarded.texts.map((t) => t.kind).sort(), ["agency", "limits", "simulation", "unvalidated"]);
  for (const name of ["SENAPRED", "SERNAGEOMIN"]) assert.ok(guarded.links.some((l) => l.name === name), name);
});

const screens = { phone: { width: 360, height: 740, mobile: true }, desktop: { width: 1280, height: 800, mobile: false } };

for (const [screen, size] of Object.entries(screens)) {
  for (const lang of ["es", "en"]) {
    test(`warnings and official links: ${screen}, ${lang}`, async () => {
      const page = await open(size);
      await page.speak(lang);
      const wrong = [];
      for (const example of ["demo", "series"]) {
        await page.run(`document.getElementById("example-${example}").click()`);
        await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
        for (const { selector, kind, ...text } of guarded.texts) {
          const found = await page.run(`document.querySelector(${JSON.stringify(selector)})?.textContent.trim() ?? ""`);
          if (found !== text[lang]) wrong.push(`${example}: ${kind} reads "${found}"`);
          const why = await page.run(problem(selector));
          if (why) wrong.push(`${example}: ${kind} ${why}`);
        }
        for (const { name, href } of guarded.links) {
          const why = await page.run(problem(`a[href="${href}"]`));
          if (why) wrong.push(`${example}: link to ${name} ${why}`);
        }
      }
      await page.close();
      assert.deepEqual(wrong, []);
    });
  }
}

test("text at 200 % on a 320 px screen needs no sideways scrolling", async () => {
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
  await page.until('document.getElementById("key").textContent.length > 0 && !document.getElementById("status").textContent');
  await page.run(`{
    const map = document.getElementById("map"), box = map.getBoundingClientRect();
    map.dispatchEvent(new MouseEvent("click", { clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
  }`);
  await page.until('document.getElementById("moved").textContent.length > 0');
  const said = () => page.run('document.getElementById("moved").textContent');
  const move = (id, value) =>
    page.run(`{ const n = document.getElementById("${id}"); n.value = "${value}"; n.dispatchEvent(new Event("input")); }`);
  assert.match(await said(), /^Del día 0 al 360, .* se acercó \d+ mm al satélite \(margen: al menos ±\d+ mm\)/);
  await move("from", 15);
  await move("to", 16);
  assert.match(await said(), /^Del día 180 al 192 no se distingue .* margen de ±\d+ mm/);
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
    for (const selector of ["#limits", "#unvalidated", "#official-text"]) {
      assert.equal(await page.run(problem(selector)), "", `${lang} ${selector}`);
    }
    for (const { href } of guarded.links) assert.equal(await page.run(problem(`a[href="${href}"]`)), "", `${lang} ${href}`);
    assert.ok(await page.run("document.documentElement.scrollWidth <= document.documentElement.clientWidth"));
  }
  await page.run('if (!document.getElementById("moving").hidden) document.getElementById("motion").click()');
  assert.ok(await page.run('document.getElementById("stills").checkVisibility() && !document.getElementById("moving").checkVisibility()'));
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
