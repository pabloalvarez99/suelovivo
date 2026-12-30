import { test } from "node:test";
import assert from "node:assert/strict";
import { TEXT } from "../src/text.ts";

// A sudden sinking can show as ground that rose, so no reading may say so alone.
test("every reading of a yearly rate, of ground coming closer, or of a difference between dates, says to believe new cracks over the map", () => {
  for (const [lang, say] of [["es", "créeles a las grietas y no a este mapa"], ["en", "believe the cracks, not this map"]]) {
    const t = TEXT[lang];
    for (const text of [t.toward("12", "5"), t.towardRate("12", "5"), t.awayRate("12", "5"), t.stillRate("5"), t.spanDiff("0", "24", "12", "5")]) {
      assert.ok(text.includes(say), `${lang}: ${text}`);
    }
  }
});

// The library gives a rate to a single jump (`one_sudden_jump_is_given_a_rate`).
test("no yearly rate is read without saying that one sudden jump can look like it", () => {
  for (const [lang, say] of [["es", /promedio: .*salto brusco de una sola vez/], ["en", /average: .*one sudden jump/]]) {
    const t = TEXT[lang];
    for (const text of [t.towardRate("12", "5"), t.awayRate("12", "5"), t.rateKey("40", "6")]) assert.match(text, say);
  }
});
