// A sudden subsidence can look like still ground, so a map that paints no
// movement says so.
import assert from "node:assert/strict";
import { test } from "node:test";
import { legend } from "../src/sentences.ts";

const SAYS_NONE = { es: /no se distingue|claramente el margen/, en: /told apart|clearly exceed/ };
const JUMP = { es: /(hundimiento|salto) brusco/i, en: /sudden (subsidence|jump)/i };

test("a map that paints no movement also says that a sudden one may look so", () => {
  const manifest = { version: 2, days: [0, 90, 180, 270, 360], layers: { los: {} }, wavelength_m: 0.0555 };
  const missing = [];
  for (const lang of ["es", "en"]) {
    const said = {
      "two dates, legend": legend(lang, manifest, true, false, 0, 6).text,
      "series, legend": legend(lang, manifest, true, true, 0, 6).text,
    };
    for (const [where, text] of Object.entries(said)) {
      assert.match(text, SAYS_NONE[lang], `${lang}: ${where} was not reached`);
      if (!JUMP[lang].test(text)) missing.push(`${lang}: ${where}: ${text}`);
    }
  }
  assert.deepEqual(missing, []);
});
