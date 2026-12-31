import { curve } from "./curve";
import { firstLang, keepLang } from "./lang";
import "./style.css";
import type { Lang, Manifest, Mode, Reading, Request, Response } from "./scene";
import { compare, legend, MIN_COHERENCE, number, readingText } from "./sentences";
import { TEXT } from "./text";

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const canvas = el<HTMLCanvasElement>("map");
const relief = el<HTMLCanvasElement>("relief");
const marker = el("marker");
const worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module" });
/** Which load is on screen; see `Request`. */
let loads = 0;
type Unnumbered<T> = T extends unknown ? Omit<T, "id"> : never;
const post = (request: Unnumbered<Request>) => worker.postMessage({ ...request, id: loads });

let lang: Lang = firstLang();
let mode: Mode = "rings";
/** Which example is open: two dates, or a year of them. */
let example: "demo" | "series" = "demo";
let manifest: Manifest | undefined;
let rangeMm = 0;
let marginMm = Number.NaN;
let point: { x: number; y: number } | undefined;
let reading: Reading | undefined;
let failed: "failed" | "refused" | undefined;

function plot(): void {
  const { days, sigma_date: floor } = manifest ?? {};
  const series = reading?.series;
  const show = series?.some(Number.isFinite) && reading!.coherence >= MIN_COHERENCE && !failed;
  el("history").hidden = !show;
  if (!show || !series || !days || !floor) return;
  const c = curve(days, series, floor, 300, 120);
  el("history-line").setAttribute("d", c.line);
  el("history-band").setAttribute("d", c.band);
  el("history-top").textContent = TEXT[lang].nearer(number(lang, c.limit));
  el("history-bottom").textContent = TEXT[lang].farther(number(lang, c.limit));
  el("history-end").textContent = TEXT[lang].day(number(lang, days[days.length - 1]!));
  showSpan(series, days, floor);
}

const from = el<HTMLInputElement>("from");
const to = el<HTMLInputElement>("to");

/** Says in words what moved between the two chosen dates, and marks them. */
function showSpan(series: number[], days: number[], floor: number[]): void {
  const t = TEXT[lang];
  const [a, b] = [Number(from.value), Number(to.value)].sort((x, y) => x - y) as [number, number];
  for (const input of [from, to]) {
    const day = t.dayName(number(lang, days[Number(input.value)]!));
    input.setAttribute("aria-valuetext", day);
    el(`${input.id}-day`).textContent = day;
  }
  const span = days[days.length - 1]! - days[0]!;
  el("history-marks").setAttribute("d", [a, b].map((i) => `M${((days[i]! - days[0]!) / span) * 300} 0V120`).join(""));
  el("moved").textContent = compare(lang, days, series, floor, a, b);
}

function paint(): void {
  const t = TEXT[lang];
  document.documentElement.lang = lang === "es" ? "es-CL" : "en";
  for (const node of document.querySelectorAll<HTMLElement>("[data-t]")) {
    const value = t[node.dataset["t"] as keyof typeof t];
    if (typeof value === "string") node.textContent = value;
  }
  document.querySelector<HTMLAnchorElement>("a[data-t=floodGuide]")!.href = t.floodGuideUrl;
  canvas.setAttribute("aria-label", t.map);
  el("view").setAttribute("aria-label", t.view);
  el("examples").setAttribute("aria-label", t.examples);
  for (const m of ["rings", "mm"] as const) el(`mode-${m}`).setAttribute("aria-pressed", String(m === mode));

  el("status").textContent = failed ? t[failed] : manifest ? "" : t.loading;
  el("reading").textContent = reading ? readingText(lang, manifest, reading) : point ? t.measuring : t.tap;
  const isSeries = manifest?.version === 2;
  el("margin-note").hidden = !reading || !(manifest?.layers.los || isSeries);
  el("margin-note").textContent = isSeries ? t.rateMarginNote : t.marginNote;
  el("view").hidden = !manifest?.layers.los;
  el("legend").dataset["mode"] = isSeries ? "mm" : mode;
  for (const e of ["demo", "series"] as const) el(`example-${e}`).setAttribute("aria-pressed", String(e === example));
  // Rings are how a pair is drawn; the series has none to explain.
  el("why").hidden = isSeries;
  plot();
  // With no map there is nothing to tap and no colours to explain.
  for (const id of ["reading", "legend", "legend-notes"]) el(id).hidden = failed !== undefined;
  if (!manifest) return;
  el<HTMLAnchorElement>("how-link").href = `how.html?lang=${lang}`;
  el("title").textContent = manifest.title[lang];
  const zone = manifest.reference;
  el("zone").hidden = el("zone-key").hidden = !zone;
  if (zone) {
    el("zone").style.left = `${((zone.x + 0.5) / manifest.width) * 100}%`;
    el("zone").style.top = `${((zone.y + 0.5) / manifest.height) * 100}%`;
    el("zone").style.width = `${((2 * zone.radius_m) / (manifest.width * manifest.pixel_m)) * 100}%`;
  }
  el("synthetic").hidden = manifest.kind !== "synthetic";
  // A scene with rings alone has no measured margin to quote.
  const key = legend(lang, manifest, isSeries || mode === "mm", isSeries, rangeMm, marginMm);
  el("key").textContent = key.text;
  document.querySelector<HTMLElement>("#legend .bar")!.hidden = !key.bar;
  el("faint-key").hidden = !key.faint;
  // What the dotted points read when tapped, at the widest margin of the map.
  if (key.faint) el("faint-text").textContent = (isSeries ? t.stillRate : t.still)(number(lang, Math.ceil(marginMm)));
  el("key-order").hidden = isSeries || mode !== "rings" || !key.bar;
  el("when").textContent = manifest.dates.length
    ? manifest.dates.map((d) => `${d.slice(0, 16).replace("T", " ")} UTC`).join(" → ")
    : t.noDates;
  el("sources").textContent = manifest.attribution.length ? manifest.attribution.join(" · ") : t.inventedSource;
  if (manifest.kind === "observed") el("sources").textContent += ` · ${t.validated}`;
  el("how-text").hidden = manifest.kind !== "synthetic";

  // Maps are north-up: a round length no longer than a quarter of the width.
  const span = manifest.width * manifest.pixel_m;
  const decade = 10 ** Math.floor(Math.log10(span / 4));
  const length = decade * ([5, 2, 1].find((k) => k * decade <= span / 4) ?? 1);
  el("scale").hidden = false;
  el("scale-bar").style.width = `${(length / span) * 100}%`;
  el("scale-label").textContent = length >= 1000 ? `${number(lang, length / 1000)} km` : `${number(lang, length)} m`;
}

function select(x: number, y: number): void {
  if (!manifest) return;
  point = {
    x: Math.min(manifest.width - 1, Math.max(0, x)),
    y: Math.min(manifest.height - 1, Math.max(0, y)),
  };
  marker.hidden = false;
  marker.style.left = `${((point.x + 0.5) / manifest.width) * 100}%`;
  marker.style.top = `${((point.y + 0.5) / manifest.height) * 100}%`;
  // The text of the previous point must not stay beside this marker.
  reading = undefined;
  paint();
  post({ type: "read", ...point });
}

function put(target: HTMLCanvasElement, p: { width: number; height: number; rgba: ArrayBuffer }): void {
  target.width = p.width;
  target.height = p.height;
  const image = new ImageData(new Uint8ClampedArray(p.rgba), p.width, p.height);
  target.getContext("2d")?.putImageData(image, 0, 0);
}

worker.addEventListener("message", (event: MessageEvent<Response>) => {
  const message = event.data;
  // Another example was opened while this was on its way.
  if (message.id !== loads) return;
  if (message.type === "scene") {
    manifest = message.manifest;
    // The whole series until someone narrows it.
    const last = String((manifest.days?.length ?? 1) - 1);
    // The limits first: a value above the previous scene's would be clamped.
    from.max = to.max = last;
    from.value = "0";
    to.value = last;
    rangeMm = message.rangeMm;
    marginMm = message.marginMm;
    // The mode may have been changed while the scene was loading.
    post({ type: "mode", mode: manifest.version === 2 ? "mm" : mode });
  } else if (message.type === "relief") {
    put(relief, message);
  } else if (message.type === "pixels") {
    put(canvas, message);
    // The relief is already there: now the pattern appears over it, once.
    canvas.classList.add("born");
    keepOffline();
  } else if (message.type === "reading") {
    // Another point was chosen while this one was being read.
    if (message.x !== point?.x || message.y !== point.y) return;
    reading = message.reading;
    paint();
    // On a phone the answer can fall below the screen: bring it into view.
    const smooth = !matchMedia("(prefers-reduced-motion: reduce)").matches;
    el("reading").scrollIntoView({ block: "nearest", behavior: smooth ? "smooth" : "auto" });
    return;
  } else {
    console.error(message.message);
    failed = message.type === "refused" ? "refused" : "failed";
  }
  paint();
});
worker.addEventListener("error", () => {
  failed = "failed";
  paint();
});

canvas.addEventListener("click", (event) => {
  const box = canvas.getBoundingClientRect();
  select(
    Math.floor(((event.clientX - box.left) / box.width) * canvas.width),
    Math.floor(((event.clientY - box.top) / box.height) * canvas.height),
  );
});

canvas.addEventListener("keydown", (event) => {
  const moves: Record<string, [number, number]> = {
    ArrowLeft: [-1, 0],
    ArrowRight: [1, 0],
    ArrowUp: [0, -1],
    ArrowDown: [0, 1],
  };
  const move = moves[event.key];
  if (!move || !manifest) return;
  event.preventDefault();
  const step = event.shiftKey ? 1 : 8;
  const from = point ?? { x: manifest.width >> 1, y: manifest.height >> 1 };
  select(from.x + move[0] * step, from.y + move[1] * step);
});

for (const m of ["rings", "mm"] as const) {
  el(`mode-${m}`).addEventListener("click", () => {
    mode = m;
    if (manifest) post({ type: "mode", mode });
    paint();
  });
}
for (const input of [from, to]) input.addEventListener("input", plot);
/** Opens one of the two examples, forgetting the previous one. */
function openExample(name: "demo" | "series"): void {
  example = name;
  manifest = reading = point = failed = undefined;
  marker.hidden = true;
  canvas.classList.remove("born");
  const file = name === "demo" ? "data/demo/scene.json" : "data/series/scene.json";
  loads++;
  post({ type: "load", url: new URL(file, document.baseURI).href, mode: name === "series" ? "mm" : mode });
  paint();
}
for (const name of ["demo", "series"] as const) {
  el(`example-${name}`).addEventListener("click", () => {
    if (name !== example) openExample(name);
  });
}
el("lang").addEventListener("click", () => {
  lang = lang === "es" ? "en" : "es";
  keepLang(lang);
  paint();
});

openExample("demo");
let keeping = false;
/** Saves everything for use offline, once the first map no longer needs the line. */
function keepOffline(): void {
  if (keeping || !import.meta.env.PROD || !("serviceWorker" in navigator)) return;
  keeping = true;
  // Blocked storage refuses the worker: the page works, only not offline.
  navigator.serviceWorker.register("sw.js").catch(() => {});
}
