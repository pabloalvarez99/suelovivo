// Sentences that must reach the reader letter by letter, wherever the page says them.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { HOW } from "../src/how-text.ts";
import { legend, readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
const { approved } = JSON.parse(read("protected-texts.json"));
/** A page as read without scripts: phone links and bold may split a sentence, its words may not change. */
const plain = (html) => html.replace(/<!--[\s\S]*?-->/g, " ").replace(/<\/?(a|b|strong|em|span)\b[^>]*>/g, "").replace(/<[^>]*>/g, "\n").replace(/[ \t]+/g, " ");

const manifest = { version: 2, days: [0, 90, 180, 270, 360], layers: {}, wavelength_m: 0.0555 };
/** What the code says, for the sentences that are never written in a page. */
const BUILT = {
  S8: () => [readingText("es", manifest, { height: NaN, coherence: 0.9 })],
  // A series speaks of a yearly trend instead, so this is the map of two dates.
  S10: () => [legend("es", manifest, true, false, 0, 6).text],
};

test("the list of sentences is whole", () => {
  assert.deepEqual(approved.map((a) => a.id), ["S1", "S2", "S4", "S5", "S6", "S7", "S8", "S9", "S10"]);
  for (const { id, es } of approved) assert.ok(es.length > 40, id);
});

for (const id of ["S1", "S2", "S4", "S5", "S6", "S7", "S8", "S9", "S10"]) {
  test(`${id} is said letter by letter`, () => {
    const entry = approved.find((a) => a.id === id);
    assert.ok(entry, `${id} is not on the list`);
    const { key, es } = entry;
    const said = BUILT[id]?.() ?? [TEXT.es[key], ...(key in HOW.es ? [HOW.es[key]] : [])];
    for (const text of said) assert.ok(text.includes(es), text);
    if (BUILT[id]) return;
    const pages = ["index.html", "how.html"].map(read).filter((html) => html.includes(`data-t="${key}"`));
    assert.ok(pages.length, "no page says it without scripts");
    for (const html of pages) assert.ok(plain(html).includes(es), plain(html).slice(0, 200));
  });
}
