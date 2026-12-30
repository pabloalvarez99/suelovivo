// What the HTML says before any script runs is what the script would write.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { HOW } from "../src/how-text.ts";
import { TEXT } from "../src/text.ts";

const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");

/** Visible text of a fragment of HTML, with runs of space collapsed. */
const plain = (html) => html.replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();

for (const [name, words] of [["index.html", TEXT], ["how.html", HOW]]) {
  test(`${name}: the written text is the Spanish of the script`, () => {
    const html = read(name);
    let compared = 0;
    for (const [, , key, text] of html.matchAll(/<(\w+)[^>]*\sdata-t="(\w+)"[^>]*>([^<]*)<\/\1>/g)) {
      if (!text) continue;
      assert.equal(text, words.es[key], key);
      compared++;
    }
    assert.ok(compared >= 5, `only ${compared} compared`);
  });

  test(`${name}: without JavaScript the warnings are also there in English`, () => {
    const english = [...read(name).matchAll(/<noscript>([\s\S]*?)<\/noscript>/g)].map((m) => plain(m[1])).join(" ");
    const keys = name === "how.html" ? ["limits", "unvalidated", "official", "officialExamples", "officialFlowIf", "officialFlow", "officialAfter"] : ["short", "synthetic", "limits", "season", "sudden", "suddenExample", "unvalidated", "official", "officialExamples", "officialFlowIf", "officialFlow", "officialAfter", "near", "nearText", "nearAsk"];
    for (const key of keys) assert.ok(english.includes(words.en[key]), `${key} is missing`);
    for (const site of ["senapred.cl", "sismologia.cl", "sernageomin.cl"]) {
      assert.equal([...read(name).matchAll(/<noscript>[\s\S]*?<\/noscript>/g)].some((m) => m[0].includes(site)), true, site);
    }
  });
}

test("without JavaScript every Spanish text about the map has its English pair", () => {
  const html = read("index.html");
  const outside = html.replace(/<noscript>[\s\S]*?<\/noscript>/g, "");
  const english = [...html.matchAll(/<noscript>([\s\S]*?)<\/noscript>/g)].map((m) => plain(m[1])).join(" ");
  const missing = [];
  let seen = 0;
  // Paragraphs, their spans and the cells of the table: headings, buttons and labels are not warnings.
  for (const [, key] of outside.matchAll(/<(?:p|span|th|td)\b[^>]*\sdata-t="(\w+)"[^>]*>[^<]+</g)) {
    if (key === "more") continue;
    seen++;
    if (!english.includes(TEXT.en[key])) missing.push(key);
  }
  assert.ok(seen >= 15, `only ${seen} texts seen`);
  assert.deepEqual(missing, []);
});

test("in English without JavaScript, what to do in an emergency comes before any waiting time", () => {
  const english = read("index.html").match(/<div id="warnings-en"[\s\S]*?<\/noscript>/)[0];
  const at = (words) => {
    assert.ok(english.includes(words), words);
    return english.indexOf(words);
  };
  for (const site of [TEXT.en.official, "https://senapred.cl"]) assert.ok(at(site) < at("With one year of data"), site);
  assert.ok(at(TEXT.en.official) < at("This is a simulation"));
});
