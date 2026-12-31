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

/** Every text of the site in one language: both scripts, both pages as written, and the protected list. */
function everything(lang) {
  const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
  const plain = (html) => html.replace(/<!--[\s\S]*?-->|<style>[\s\S]*?<\/style>/g, " ").replace(/<\/(p|h\d|li|td|th|button|a)>/g, "\n").replace(/<[^>]*>/g, " ");
  const texts = [TEXT, HOW].flatMap((words) => Object.values(words[lang])).flat().filter((words) => typeof words === "string");
  texts.push(...JSON.parse(read("protected-texts.json")).texts.map((text) => text[lang]));
  for (const name of ["index.html", "how.html"]) {
    const html = read(name);
    const english = html.match(/<div id="warnings-en"[\s\S]*?<\/div>/)[0];
    texts.push(...plain(lang === "en" ? english : html.replace(english, "")).split("\n"));
  }
  return texts.map((text) => text.replace(/\s+/g, " ").trim()).filter(Boolean);
}
const sentences = (text) => text.split(/(?<=[.?!])\s+/);

// A route or a shelter that is right for one reader leads another onto a bridge or a cracked house.
// The page only says to get away from a watercourse, and sends the rest to SENAPRED's guide.
test("near a watercourse the notice only says to get away, and links the official guide in each language", () => {
  const ends = {
    es: "Aléjate ya de toda quebrada o cauce, aunque esté seco, y no lo cruces a pie ni en vehículo, ni siquiera por un puente. Si en ese momento una autoridad te indica por dónde salir, sigue esa indicación.",
    en: "Move away now from any ravine or watercourse, even a dry one, and do not cross it on foot or in a vehicle, not even by a bridge. If at that moment the authorities tell you which way to leave, follow their directions.",
  };
  const routes = { es: /punto de encuentro|costado|terreno alto|piso alto|techo/i, en: /meeting point|sideways|uphill|high.*ground|upper floor|roof/i };
  for (const lang of ["es", "en"]) {
    assert.ok(TEXT[lang].officialExamples.endsWith(ends[lang]), lang);
    assert.doesNotMatch(notice(TEXT[lang]), routes[lang]);
    assert.equal(HOW[lang].floodGuideUrl, TEXT[lang].floodGuideUrl, lang);
  }
  assert.notEqual(TEXT.es.floodGuideUrl, TEXT.en.floodGuideUrl);
  for (const name of ["index.html", "how.html"]) {
    const html = readFileSync(new URL(`../${name}`, import.meta.url), "utf8");
    for (const lang of ["es", "en"]) {
      const link = html.split(`href="${TEXT[lang].floodGuideUrl}"`);
      assert.equal(link.length - 1, 1, `${name}: the guide in ${lang}`);
      assert.match(link[1], new RegExp(`^[^>]*>${TEXT[lang].floodGuide.replace(/[()]/g, "\\$&")}</a>`), name);
    }
  }
});

// "Without using bridges" also closes the bridge over a road by which the fire service is leading people out.
test("a bridge is only ruled out for crossing the watercourse, and whoever directs the way out comes first", () => {
  const rules = {
    es: { bridge: /puente/i, crossing: /cauce.* no lo cruces .*ni siquiera por un puente\.$/, then: /^Si en ese momento una autoridad te indica por dónde salir, sigue esa indicación\.$/ },
    en: { bridge: /bridge/i, crossing: /watercourse.* do not cross it .*not even by a bridge\.$/, then: /^If at that moment the authorities tell you which way to leave, follow their directions\.$/ },
  };
  for (const lang of ["es", "en"]) {
    const { bridge, crossing, then } = rules[lang];
    const wrong = [];
    let seen = 0;
    for (const text of everything(lang)) {
      const said = sentences(text);
      said.forEach((sentence, i) => {
        if (!bridge.test(sentence)) return;
        seen++;
        if (!crossing.test(sentence) || !then.test(said[i + 1] ?? "")) wrong.push(text);
      });
    }
    assert.ok(seen >= 5, `${lang}: only ${seen} sentences on bridges seen`);
    assert.deepEqual(wrong, []);
  }
});

// A call, or a place to make it from, must not hold back someone who still has a stair to climb.
test("whoever cannot get out protects themselves first and then calls, and no text says where to call from", () => {
  const rules = {
    es: {
      first: "Si no puedes salir o alejarte, protégete primero en el lugar más seguro que alcances: ante un aluvión, lo más alto y firme que tengas cerca.",
      calls: /\(13[23]\)/, waits: /^(Luego llama a .* apenas puedas hacerlo sin ponerte en más peligro\.$|Tras ponerte a salvo, )/,
      stay: /desde (donde|el lugar)|donde est[áé]s|quédate|no te muevas/i,
    },
    en: {
      first: "If you cannot get out or get away, first protect yourself in the safest place you can reach: in a mudslide, the highest and sturdiest place near you.",
      calls: /\(13[23]\)/, waits: /^(Then call .* as soon as you can do so without putting yourself in more danger\.$|Once safe, )/,
      stay: /from where|where you are|\bstay\b|do not move/i,
    },
  };
  for (const lang of ["es", "en"]) {
    const { first, calls, waits, stay } = rules[lang];
    const wrong = [];
    let seen = 0;
    for (const text of everything(lang)) {
      if (stay.test(text)) wrong.push(`holds the reader: ${text}`);
      const said = sentences(text);
      said.forEach((sentence, i) => {
        if (!calls.test(sentence)) return;
        seen++;
        if (!waits.test(sentence)) wrong.push(`calls too soon: ${sentence}`);
        // "Then" needs what comes before it.
        if (/^(Luego|Then)/.test(sentence) && said[i - 1] !== first) wrong.push(`what comes first is missing: ${sentence}`);
      });
    }
    assert.ok(seen >= 10, `${lang}: only ${seen} sentences with a number seen`);
    assert.ok(TEXT[lang].officialAfter.startsWith(first), lang);
    assert.deepEqual(wrong, []);
  }
});

// Asking which way to evacuate is for before: read in an emergency, it is a wait for an answer.
test("whoever is sent to ask how to evacuate is told not to wait for the answer in danger", () => {
  const rules = {
    es: { asks: /evacuar/, ahead: /^Para saber con tiempo /, ends: "Si hay peligro o dudas de tu seguridad, no esperes una respuesta: ponte a resguardo de inmediato." },
    en: { asks: /evacuate/, ahead: /^To find out ahead of time /, ends: "If you are in danger or unsure whether you are safe, do not wait for an answer: get to safety immediately." },
  };
  for (const lang of ["es", "en"]) {
    const { asks, ahead, ends } = rules[lang];
    const found = everything(lang).filter((text) => asks.test(text));
    assert.ok(found.length >= 3, `${lang}: only ${found.length} texts on evacuating seen`);
    for (const text of found) {
      assert.match(sentences(text).find((sentence) => asks.test(sentence)), ahead);
      assert.ok(text.includes(ends), text);
    }
  }
});

// Whoever edits the notice must be able to check it, and whoever reviews it to open what it rests on.
test("every sentence of the notice has its official source written down", () => {
  const sources = readFileSync(new URL("../../docs/notice-sources.md", import.meta.url), "utf8");
  const missing = [];
  for (const key of [...PARTS, "nearAsk"]) {
    for (const lang of ["es", "en"]) for (const sentence of sentences(TEXT[lang][key])) if (!sources.includes(sentence)) missing.push(`${lang}: ${sentence}`);
  }
  assert.deepEqual(missing, []);
});

// "No collapse warnings" is also how a quiet day is announced.
test("the short warning says what the page does not do, never that there are no warnings", () => {
  const starts = { es: "Esta página no avisa derrumbes. ", en: "This page does not warn of collapses. " };
  const calm = { es: /\b(no hay|sin|ning[úu]n[ao]?) (avisos?|alertas?|advertencias?)\b/i, en: /\bno (\w+ )?(warnings?|alerts?)\b/i };
  for (const lang of ["es", "en"]) {
    assert.ok(TEXT[lang].short.startsWith(starts[lang]), TEXT[lang].short);
    assert.deepEqual(everything(lang).filter((text) => calm[lang].test(text)), []);
  }
});
