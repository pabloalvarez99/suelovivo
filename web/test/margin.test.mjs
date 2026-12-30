import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const source = readFileSync(new URL("../src/text.ts", import.meta.url), "utf8");

test("the yearly margin is only quoted with the condition it was tested under", () => {
  const notes = [...source.matchAll(/^ {2}rateMarginNote: "(.*)",$/gm)].map((m) => m[1]);
  assert.equal(notes.length, 2);
  assert.match(notes[0], /solo en simulación.*al menos 92 de cada 100 veces si el suelo sube y baja suavemente una vez al año \(una onda sinusoidal\)\. Con otro vaivén, aunque se repita igual cada año, en un ensayo bajó a 74 de cada 100/);
  assert.match(notes[1], /only been tested in simulation.*at least 92 times in 100 if the ground rises and falls smoothly once a year \(a sine wave\)\. With another swing, even one that repeats the same every year, one trial gave 74 in 100/);
  const seasons = [...source.matchAll(/^ {2}season: "(.*)",$/gm)].map((m) => m[1]);
  assert.match(seasons[0], /al menos 92 de cada 100 veces en simulaciones .*una onda sinusoidal\).*bajó a 74 de cada 100/);
  assert.match(seasons[1], /at least 92 times in 100 in simulations .*a sine wave\).*one trial gave 74 in 100/);
});

const rust = (path) => readFileSync(new URL(`../../crates/timeseries/${path}`, import.meta.url), "utf8");

test("the page gives up on a rate at the same span as the library", () => {
  const main = readFileSync(new URL("../src/sentences.ts", import.meta.url), "utf8");
  assert.equal(main.match(/const MIN_RATE_DAYS = (\d+);/)[1], rust("src/lib.rs").match(/const MIN_RATE_DAYS: f64 = (\d+)\.0;/)[1]);
});

test("the figures for a slow sinking are those of the library's table", () => {
  const seen = (months) => rust("README.md").match(new RegExp(`^\\| ${months} \\|.*\\| (\\d+) %, \\d+ %, \\d+ % \\|$`, "m"))[1];
  const [one, two, three] = [seen(12), seen(24), seen(36)];
  assert.ok(source.includes(`pintaba uno de 5 mm por año en ${one} de cada 100 puntos de su centro con 1 año, en ${two} con 2 y en ${three} con 3`));
  assert.ok(source.includes(`painted one of 5 mm a year at ${one} in 100 points of its centre with 1 year, ${two} with 2 and ${three} with 3`));
});

test("every other 95 on the page says it comes from a simulation", () => {
  const lines = source.split("\n").filter((line) => /\b95\b/.test(line));
  assert.equal(lines.length, 4);
  for (const line of lines) assert.match(line, /simula/i, line.slice(0, 60));
});

test("no page writes a 95 of its own, outside the texts checked above", () => {
  for (const name of ["index.html", "how.html"]) {
    const html = readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
    for (const line of html.split("\n").filter((l) => /\b95\b/.test(l))) assert.match(line, /simula/i, `${name}: ${line.trim().slice(0, 60)}`);
  }
});

test("the 95 of how it was made names the two dates, not the yearly rate", () => {
  assert.match(source, /howText: "En «Dos fechas», .*95 de cada 100/);
  assert.match(source, /howText: "In “Two dates”, .*95 points in 100/);
});

test("the 74 in 100 is the lowest the seasonal trials gave, not a rounder number", () => {
  const trials = readFileSync(new URL("../../docs/seasonal-fit.md", import.meta.url), "utf8");
  assert.match(trials, /With a half-year harmonic of 30 % and 12 months it was 74\.4 %/);
});

test("a yearly rate that does not stand denies a trend, never a movement", () => {
  const said = [...source.matchAll(/^ {2}(stillRate|faintTrend|noTrendStands): (.*)$/gm)].map((m) => m[2]);
  assert.equal(said.length, 6);
  for (const text of said) {
    assert.match(text, /tendencia anual|yearly trend/);
    assert.match(text, /puede haberse movido durante el año|may have moved during the year/);
    // The curve can hide a jump too: nobody is sent to it without being told.
    if (/curva|curve/.test(text)) assert.match(text, /salto brusco puede no verse en ella|sudden jump may not show there/);
    assert.doesNotMatch(text, /no se distingue movimiento|[Nn]o movement/);
  }
});
