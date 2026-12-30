// What must be said in every state of the legend and of the comparison between
// dates. A notice that one state has and another lost is how readers get misled.
import assert from "node:assert/strict";
import { test } from "node:test";
import { compare, legend } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const NOTICES = {
  still: { es: /no significa que (el suelo )?esté quieto/i, en: /does not mean the ground is still/i },
  simulation: { es: /probado solo en simulación: con imágenes reales será peor/i, en: /only tested in simulation: with real images it will be worse/i },
  slant: { es: /en diagonal/i, en: /slant/i },
  notHeight: { es: /Es en diagonal: no es cuánto subió ni cuánto se hundió el suelo\./, en: /That is along a slanted line: not how far the ground rose or sank\./ },
  atLeast: { es: /al menos ±/i, en: /at least ±/i },
  cracks: { es: /créeles a las grietas y no a este mapa/i, en: /believe the cracks, not this map/i },
};

/** Fails naming every state and the notice it lacks. */
function check(states) {
  const missing = [];
  for (const [state, lang, said, needs] of states) {
    for (const notice of needs) if (!NOTICES[notice][lang].test(said)) missing.push(`${state}, ${lang}: ${notice} is missing`);
    if (/±0 /.test(said)) missing.push(`${state}, ${lang}: a margin of zero is printed`);
  }
  assert.deepEqual(missing, []);
}

test("every state of the legend keeps its notices", () => {
  const manifest = { version: 2, layers: {}, wavelength_m: 0.0555 };
  const views = { rate: [true, true], millimetres: [true, false], rings: [false, false] };
  const margins = { "margin zero": [40, 0], "nothing stands": [0, 6], "something stands": [40, 6] };
  const states = [];
  for (const lang of ["es", "en"]) {
    for (const [view, [painted, isSeries]] of Object.entries(views)) {
      for (const [state, [range, margin]] of Object.entries(margins)) {
        const key = legend(lang, manifest, painted, isSeries, range, margin);
        // The rings are the phase itself: they are drawn whether or not anything exceeds its margin.
        const colours = state === "something stands" || (view === "rings" && state === "nothing stands");
        const needs = [colours ? "slant" : "still", ...(isSeries ? ["simulation"] : [])];
        states.push([`${view} legend, ${state}`, lang, `${key.text} ${key.faint ? TEXT[lang][isSeries ? "faintTrend" : "faint"] : ""}`, needs]);
      }
    }
  }
  check(states);
});

test("every state of the comparison between dates keeps its notices", () => {
  const cases = {
    "margin zero": [[0, 0, 40], [0, 0, 0], ["still", "cracks"]],
    "nothing exceeds": [[0, 0, 2], [0, 1.6, 1.6], ["still", "cracks", "notHeight", "atLeast"]],
    "something exceeds": [[0, 0, 40], [0, 1.6, 1.6], ["cracks", "notHeight", "atLeast"]],
  };
  const states = [];
  for (const lang of ["es", "en"]) {
    for (const [state, [series, floor, needs]] of Object.entries(cases)) {
      // Both directions: neither may drop a notice.
      for (const sign of [1, -1]) {
        const said = compare(lang, [0, 12, 24], series.map((v) => sign * v), floor, 0, 2);
        states.push([`comparison, ${state}`, lang, said, needs]);
      }
    }
  }
  check(states);
});

// SERNAGEOMIN lists new or widening cracks and leaning trees, posts or walls as
// early signs of a landslide; SENAPRED's order in one is shelter first, then tell.
test("signs on a slope, a road or a house also mean moving away first, and telling after", () => {
  const signs = {
    es: [/grietas nuevas/, /se ensanchan/, /en el suelo \(ladera, camino o patio\) o en una casa, sus muros o cimientos/, /inclinarse árboles, postes o muros/],
    en: [/new cracks/, /widen/, /in the ground \(slope, road or yard\) or in a house, its walls or foundations/, /trees, posts or walls start to lean/],
  };
  const order = { es: ["aléjate primero", "ponte a resguardo ya", "Después avisa", "132", "133", "municipalidad"], en: ["move away first", "get to safety now", "Then call", "132", "133", "town hall"] };
  const told = {
    es: [
      "Si una grieta no crece o no sabes desde cuándo está, avísala igual a tu municipalidad.",
      "Si la primera vez que miras ya hay árboles, postes o muros inclinados, avísalo igual a tu municipalidad.",
    ],
    en: [
      "If a crack is not growing or you do not know how long it has been there, report it to your town hall too.",
      "If trees, posts or walls are already leaning the first time you look, report that to your town hall too.",
    ],
  };
  for (const lang of ["es", "en"]) {
    const text = TEXT[lang].official;
    const act = text.indexOf(order[lang][0]);
    assert.ok(act > 0, `${lang}: ${text}`);
    for (const sign of signs[lang]) assert.ok(text.search(sign) >= 0 && text.search(sign) < act, `${lang}: ${sign}`);
    // Seen on a calm day, or of unknown age: still told to the town hall (SENAPRED, prevention).
    for (const also of told[lang]) assert.ok(text.indexOf(also) > act, `${lang}: ${also}`);
    const at = order[lang].map((words) => text.indexOf(words));
    assert.deepEqual(at, at.filter((i) => i >= 0).sort((a, b) => a - b), `${lang}: ${text}`);
  }
});
