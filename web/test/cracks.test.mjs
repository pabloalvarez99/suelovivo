import { test } from "node:test";
import assert from "node:assert/strict";
import { TEXT } from "../src/text.ts";

// A sudden sinking can show as ground that rose, so no reading may say so alone.
test("every reading of ground coming closer, or of a difference between dates, says to believe new cracks over the map", () => {
  for (const [lang, say] of [["es", "créeles a las grietas y no a este mapa"], ["en", "believe the cracks, not this map"]]) {
    const t = TEXT[lang];
    for (const text of [t.toward("12", "5"), t.towardRate("12", "5"), t.spanDiff("0", "24", "12", "5")]) {
      assert.ok(text.includes(say), `${lang}: ${text}`);
    }
  }
});
