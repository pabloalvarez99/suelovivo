import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const source = readFileSync(new URL("../src/text.ts", import.meta.url), "utf8");

test("the yearly margin is only quoted with the condition it was tested under", () => {
  const notes = [...source.matchAll(/^ {2}rateMarginNote: "(.*)",$/gm)].map((m) => m[1]);
  assert.equal(notes.length, 2);
  assert.match(notes[0], /al menos 93 de cada 100, en simulación y con un vaivén anual regular\..*puede fallar bastante más/);
  assert.match(notes[1], /at least 93 times in 100, in simulation and with a regular yearly swing\..*it can miss far more often/);
  const seasons = [...source.matchAll(/^ {2}season: "(.*)",$/gm)].map((m) => m[1]);
  assert.match(seasons[0], /al menos 93 de cada 100, en simulación y con un vaivén anual regular/);
  assert.match(seasons[1], /at least 93 times in 100, in simulation and with a regular yearly swing/);
});

const rust = (path) => readFileSync(new URL(`../../crates/timeseries/${path}`, import.meta.url), "utf8");

test("the page gives up on a rate at the same span as the library", () => {
  const main = readFileSync(new URL("../src/sentences.ts", import.meta.url), "utf8");
  assert.equal(main.match(/const MIN_RATE_DAYS = (\d+);/)[1], rust("src/lib.rs").match(/const MIN_RATE_DAYS: f64 = (\d+)\.0;/)[1]);
});

test("the figures for a slow sinking are those of the library's table", () => {
  const seen = (months) => rust("README.md").match(new RegExp(`^\\| ${months} \\| [^|]+\\| [^|]+\\| (\\d+) % \\|`, "m"))[1];
  const [one, two, three] = [seen(12), seen(24), seen(36)];
  assert.ok(source.includes(`en ${one} de cada 100 puntos de su centro con 1 año, en ${two} con 2 y en ${three} con 3`));
  assert.ok(source.includes(`at ${one} in 100 points of its centre with 1 year, ${two} with 2 and ${three} with 3`));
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
