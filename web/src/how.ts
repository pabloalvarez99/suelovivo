import "./style.css";
import { SECONDS, STILLS, frame, scene } from "./draw";
import { HOW } from "./how-text";
import { firstLang, keepLang } from "./lang";
import type { Lang } from "./scene";

const el = <T extends Element = HTMLElement>(id: string) => document.getElementById(id) as unknown as T;

let lang: Lang = firstLang();

const clock = el<HTMLInputElement>("clock");
const still = matchMedia("(prefers-reduced-motion: reduce)");
let moving = !still.matches;
let playing = moving;
let t = 0;
let before: number | undefined;

function show(): void {
  const text = HOW[lang].scenes[scene(t)]!;
  el("stage").innerHTML = frame(t);
  clock.value = String(Math.round(t * 10));
  clock.setAttribute("aria-valuetext", text);
  el("caption").textContent = text;
}

function tick(now: number): void {
  if (!playing) return;
  t = Math.min(SECONDS - 0.1, t + (now - (before ?? now)) / 1000);
  before = now;
  show();
  if (t < SECONDS - 0.1) requestAnimationFrame(tick);
  else setPlaying(false);
}

function setPlaying(on: boolean): void {
  playing = on;
  el("play").textContent = on ? HOW[lang].pause : HOW[lang].play;
  before = undefined;
  if (on) requestAnimationFrame(tick);
}

function paint(): void {
  const words = HOW[lang];
  document.documentElement.lang = lang === "es" ? "es-CL" : "en";
  document.title = `${words.title} · suelovivo`;
  for (const node of document.querySelectorAll<HTMLElement>("[data-t]")) {
    const value = words[node.dataset["t"] as keyof typeof words];
    if (typeof value === "string") node.textContent = value;
  }
  document.querySelector<HTMLAnchorElement>("a[data-t=floodGuide]")!.href = words.floodGuideUrl;
  document.querySelector<HTMLAnchorElement>("a[data-t=back]")!.href = `./?lang=${lang}`;
  clock.setAttribute("aria-label", words.clock);
  el("moving").hidden = !moving;
  el("stills").hidden = moving;
  el("motion").textContent = moving ? words.still : words.animated;
  el("stills").innerHTML = STILLS.map(
    (at, i) => `<li><svg viewBox="0 0 320 240" aria-hidden="true">${frame(at)}</svg><p>${words.scenes[i]!}</p></li>`,
  ).join("");
  show();
}

el("lang").addEventListener("click", () => {
  lang = lang === "es" ? "en" : "es";
  keepLang(lang);
  paint();
  setPlaying(playing);
});
el("motion").addEventListener("click", () => {
  moving = !moving;
  paint();
  setPlaying(false);
});
el("play").addEventListener("click", () => {
  if (!playing && t >= SECONDS - 0.1) t = 0;
  setPlaying(!playing);
});
clock.addEventListener("input", () => {
  t = Math.min(SECONDS - 0.1, Number(clock.value) / 10);
  setPlaying(false);
  show();
});
still.addEventListener("change", () => {
  if (!still.matches) return;
  moving = false;
  paint();
  setPlaying(false);
});

paint();
setPlaying(playing);
