// A sudden subsidence can look like still ground, so nothing that says no
// movement can be told apart may stop there.
import assert from "node:assert/strict";
import { test } from "node:test";
import { compare, legend, readingText } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const SAYS_NONE = { es: /no se distingue|claramente el margen/, en: /told apart|clearly exceed/ };
const JUMP = { es: /(hundimiento|salto) brusco/i, en: /sudden (subsidence|jump)/i };

test("whatever says that no movement can be told apart also says that a sudden one may look so", () => {
  const manifest = { version: 2, days: [0, 90, 180, 270, 360], layers: { los: {} }, wavelength_m: 0.0555 };
  const point = (more) => ({ height: 1, coherence: 0.9, ...more });
  const missing = [];
  for (const lang of ["es", "en"]) {
    const t = TEXT[lang];
    const said = {
      "two dates, point": readingText(lang, { ...manifest, version: 1 }, point({ los: 1, sigma: 3 })),
      "series, point": readingText(lang, manifest, point({ velocity: 1, ci95: 6, series: [0, 1, 2, 3, 4] })),
      "between two dates": compare(lang, [0, 12, 24], [0, 0, 2], [0, 1.6, 1.6], 0, 2),
      "two dates, legend": legend(lang, manifest, true, false, 0, 6).text,
      "series, legend": legend(lang, manifest, true, true, 0, 6).text,
      "two dates, dotted": t.faint,
      "series, dotted": t.faintTrend,
    };
    for (const [where, text] of Object.entries(said)) {
      assert.match(text, SAYS_NONE[lang], `${lang}: ${where} was not reached`);
      if (!JUMP[lang].test(text)) missing.push(`${lang}: ${where}: ${text}`);
    }
  }
  assert.deepEqual(missing, []);
});
