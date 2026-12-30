import { test } from "node:test";
import assert from "node:assert/strict";
import { TEXT } from "../src/text.ts";

// The library gives a rate to a single jump (`one_sudden_jump_is_given_a_rate`).
test("no yearly rate is read without saying that one sudden jump can look like it", () => {
  for (const [lang, say] of [["es", /promedio: .*salto brusco de una sola vez/], ["en", /average: .*one sudden jump/]]) {
    const t = TEXT[lang];
    for (const text of [t.towardRate("12", "5"), t.awayRate("12", "5"), t.rateKey("40", "6")]) assert.match(text, say);
  }
});
