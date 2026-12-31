import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const source = readFileSync(new URL("../src/text.ts", import.meta.url), "utf8");

test("the yearly margin never quotes 95 without saying that seasons break it", () => {
  const notes = [...source.matchAll(/^ {2}rateMarginNote: "(.*)",$/gm)].map((m) => m[1]);
  assert.equal(notes.length, 2);
  assert.match(notes[0], /95 de cada 100.*Vale solo si el suelo no sube y baja con las estaciones; si lo hace, puede fallar casi siempre/);
  assert.match(notes[1], /95 times in 100.*only holds if the ground does not rise and fall with the seasons; if it does, it can fail almost always/);
});

const rust = (path) => readFileSync(new URL(`../../crates/timeseries/${path}`, import.meta.url), "utf8");

test("the page gives up on a rate at the same span as the library", () => {
  const main = readFileSync(new URL("../src/sentences.ts", import.meta.url), "utf8");
  assert.equal(main.match(/const MIN_RATE_DAYS = (\d+);/)[1], rust("src/lib.rs").match(/const MIN_RATE_DAYS: f64 = (\d+)\.0;/)[1]);
});

test("the note on slow sinking quotes no figure of the simulation", () => {
  const notes = [...source.matchAll(/^ {2}slow: "(.*)",$/gm)].map((m) => m[1]);
  assert.equal(notes.length, 2);
  for (const note of notes) assert.doesNotMatch(note, /\d/);
});

test("every other 95 on the page says it comes from a simulation", () => {
  const lines = source.split("\n").filter((line) => /\b95\b/.test(line));
  assert.equal(lines.length, 6);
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
