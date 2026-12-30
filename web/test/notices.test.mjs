// What must be said in every state of the legend and of the comparison between
// dates. A notice that one state has and another lost is how readers get misled.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { HOW } from "../src/how-text.ts";
import { compare, legend } from "../src/sentences.ts";
import { TEXT } from "../src/text.ts";

const NOTICES = {
  still: { es: /no significa que (el suelo )?esté quieto/i, en: /does not mean the ground is still/i },
  simulation: { es: /probado solo en simulación: con imágenes reales será peor/i, en: /only tested in simulation: with real images it will be worse/i },
  slant: { es: /en diagonal/i, en: /slant/i },
  notHeight: { es: /Es en diagonal: no es cuánto subió ni cuánto se hundió el suelo\./, en: /That is along a slanted line: not how far the ground rose or sank\./ },
  atLeast: { es: /al menos ±/i, en: /at least ±/i },
  cracks: { es: /grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa/i, en: /new or widening cracks, believe the cracks, not this map/i },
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

// The notice is three paragraphs, read in this order.
const PARTS = ["official", "officialExamples", "officialAfter"];
const notice = (words) => PARTS.map((key) => words[key]).join(" ");

// A closed list of signs always leaves someone out: the general rule leads and the list is examples.
test("the first paragraph covers any emergency, a new crack and any sign of danger", () => {
  const needs = {
    es: ["emergencia", "una grieta nueva", "cualquier señal de peligro", "deja de usar esta página", "sigue las instrucciones de las autoridades", "ponte a resguardo de inmediato, sin esperar una alerta"],
    en: ["In an emergency", "a new crack", "any sign of danger", "stop using this page", "follow official instructions", "get to safety immediately. Do not wait for an alert"],
  };
  for (const lang of ["es", "en"]) {
    for (const words of needs[lang]) assert.ok(TEXT[lang].official.includes(words), `${lang}: ${words}`);
    assert.match(TEXT[lang].officialExamples, lang === "es" ? /^Algunos ejemplos son / : /^Examples include /);
    for (const key of PARTS) assert.equal(HOW[lang][key], TEXT[lang][key], `${lang}: ${key}`);
  }
});

// Read on its own, "report it to your town hall" can keep someone beside a widening crack. So every
// sentence that says to tell the municipality waits to be safe, or for there to be no immediate danger.
test("nothing says to tell the municipality before getting to safety", () => {
  const rules = {
    es: { tells: /\b(avisa|informa)\b.*municipalidad/i, waits: /^(Tras ponerte a salvo\b|Si no hay peligro inmediato\b)/, order: "ponte a resguardo" },
    en: { tells: /\b(notify|report)\b.*municipality/i, waits: /^(Once safe\b|If there is no immediate danger\b)/, order: "get to safety" },
  };
  const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
  const plain = (html) => html.replace(/<a\b[^>]*>[^<]*<\/a>/g, " ").replace(/<[^>]*>/g, " ").replace(/\s+/g, " ").trim();
  const guarded = JSON.parse(read("protected-texts.json")).texts.filter((text) => text.kind === "agency");
  const blocks = [];
  for (const lang of ["es", "en"]) {
    for (const words of [TEXT, HOW]) blocks.push([lang, notice(words[lang])]);
    blocks.push([lang, guarded.map((text) => text[lang]).join(" ")]);
  }
  for (const name of ["index.html", "how.html"]) {
    const html = read(name);
    blocks.push(["es", plain(html.match(/<div class="order">([\s\S]*?)<\/div>/)?.[1] ?? "")]);
    blocks.push(["en", plain(html.match(/<div id="warnings-en"[\s\S]*?<\/div>/)?.[0] ?? "")]);
  }
  const wrong = new Set();
  for (const [lang, block] of blocks) {
    const { tells, waits, order } = rules[lang];
    const said = block.split(/(?<=\.)\s+/).filter((part) => tells.test(part));
    if (said.length !== 2) wrong.add(`${lang}: ${said.length} sentences tell the municipality in: ${block}`);
    for (const sentence of said) {
      const act = block.indexOf(order);
      if (!waits.test(sentence) || act < 0 || act > block.indexOf(sentence)) wrong.add(sentence);
    }
  }
  assert.deepEqual([...wrong], []);
});

// A route or a shelter that is right for one reader leads another onto a bridge or a cracked house.
// The page only says to get away from a watercourse, and sends the rest to SENAPRED's guide.
test("near a watercourse the notice only says to get away, and links the official guide", () => {
  const ends = {
    es: "Cerca de una quebrada o un cauce, aléjate de él ya, sin cruzarlo ni pasar por puentes.",
    en: "Near a ravine or a watercourse, move away from it now, without crossing it or using bridges.",
  };
  const routes = { es: /punto de encuentro|costado|terreno alto|piso alto|techo/i, en: /meeting point|sideways|uphill|high.*ground|upper floor|roof/i };
  for (const lang of ["es", "en"]) {
    assert.ok(TEXT[lang].officialExamples.endsWith(ends[lang]), lang);
    assert.doesNotMatch(notice(TEXT[lang]), routes[lang]);
  }
  for (const name of ["index.html", "how.html"]) {
    const html = readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
    assert.equal(html.split('href="https://senapred.cl/aluviones/"').length - 1, 2, `${name}: the guide, in both languages`);
  }
});

// "Once safe, call" read alone makes someone who cannot get out wait to ask for rescue.
test("whoever cannot get out calls from where they are, before anything about once safe", () => {
  const says = {
    es: "Si no puedes salir, llama desde donde estás a Bomberos (132) o Carabineros (133).",
    en: "If you cannot get out, call the fire service (132) or Carabineros (133) from where you are.",
  };
  for (const lang of ["es", "en"]) assert.ok(TEXT[lang].officialAfter.startsWith(says[lang]), `${lang}: ${TEXT[lang].officialAfter}`);
});
