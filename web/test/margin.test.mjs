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

test("every other 95 on the page says it comes from a simulation", () => {
  const lines = source.split("\n").filter((line) => /\b95\b/.test(line));
  assert.equal(lines.length, 6);
  for (const line of lines) assert.match(line, /simula/i, line.slice(0, 60));
});
