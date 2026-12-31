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
  assert.deepEqual(approved.map((a) => a.id), ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9", "S10"]);
  for (const { id, es } of approved) assert.ok(es.length > 40, id);
});

for (const id of ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9", "S10"]) {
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

// The other sentences a reader can meet, in both languages. A figure is written here as its name.
const SENTENCES = {
  cracks: [
    "Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
    "If you see new or widening cracks, believe the cracks, not this map.",
  ],
  noRateLast: [
    "Aquí la última fecha no se pudo medir, así que no hay ritmo. No significa que el suelo esté quieto: un movimiento brusco también puede borrar la señal.",
    "The last date could not be measured here, so there is no rate. It does not mean the ground is still: a sudden movement can also erase the signal.",
  ],
  noRateShort: [
    "Aquí faltan meses de datos: con menos de un año no se puede distinguir un vaivén de las estaciones de un movimiento que sigue, así que no hay ritmo. No significa que el suelo esté quieto.",
    "Months of data are missing here: with less than a year, a seasonal swing cannot be told from a steady movement, so there is no rate. It does not mean the ground is still.",
  ],
  noLast: [
    "Además, la última fecha no se pudo medir aquí: un movimiento brusco también puede borrar la señal.",
    "The last date could not be measured here either: a sudden movement can also erase the signal.",
  ],
  noRateKey: [
    "Este mapa no pinta ningún ritmo: faltan datos para darlo. No significa que el suelo esté quieto.",
    "This map paints no rate: the data are not enough to give one. It does not mean the ground is still.",
  ],
  outside: [
    "Aquí no se sabe: este punto quedó fuera de la imagen del radar. No significa que el suelo esté quieto.",
    "Unknown here: this point fell outside the radar image. It does not mean the ground is still.",
  ],
  onlySim: [
    "Probado solo en simulación: con imágenes reales será peor.",
    "Only tested in simulation: with real images it will be worse.",
  ],
  noKey: [
    "Este mapa no pinta ningún movimiento: no hay medición. No significa que el suelo esté quieto.",
    "This map paints no movement: there is no measurement. It does not mean the ground is still.",
  ],
  noneStands: [
    "Este mapa no pinta movimiento: en ningún punto lo medido supera claramente el margen. No significa que el suelo esté quieto. Un hundimiento brusco entre dos pasadas también puede verse así.",
    "This map paints no movement: at no point does what was measured clearly exceed the margin. It does not mean the ground is still. A sudden subsidence between two passes can also look like this.",
  ],
  faint: [
    "Punteado: lo medido no supera claramente el margen, así que no se distingue movimiento. No significa que el suelo esté quieto. Un hundimiento brusco entre dos pasadas también puede verse así.",
    "Dotted: what was measured does not clearly exceed the margin, so no movement can be told apart. It does not mean the ground is still. A sudden subsidence between two passes can also look like this.",
  ],
  noTrendStands: [
    "Este mapa no pinta ninguna tendencia anual: en ningún punto supera claramente el margen. El suelo puede haberse movido durante el año. No significa que esté quieto. Un hundimiento brusco entre dos pasadas también puede verse así.",
    "This map paints no yearly trend: at no point does it clearly exceed the margin. The ground may have moved during the year. It does not mean the ground is still. A sudden subsidence between two passes can also look like this.",
  ],
  faintTrend: [
    "Punteado: la tendencia anual no supera claramente el margen, así que no se distingue. El suelo puede haberse movido durante el año: toca el punto y mira la curva, aunque un salto brusco puede no verse en ella. No significa que esté quieto.",
    "Dotted: the yearly trend does not clearly exceed the margin, so it cannot be told apart. The ground may have moved during the year: tap the point and look at the curve, though a sudden jump may not show there. It does not mean the ground is still.",
  ],
  still: [
    "Aquí no se distingue movimiento hacia el satélite ni en contra: no supera claramente el margen de ±{margin} mm. No significa que esté quieto. Un hundimiento brusco entre dos pasadas también puede verse así.",
    "No movement towards or away from the satellite can be told apart here: it does not clearly exceed the margin of ±{margin} mm. It does not mean the ground is still. A sudden subsidence between two passes can also look like this.",
  ],
  toward: [
    "Aquí el suelo se acercó {mm} mm al satélite (margen: ±{margin} mm). Comparado con el círculo punteado, y en diagonal hacia el satélite: no es cuánto subió o bajó.",
    "Here the ground came {mm} mm closer to the satellite (margin: ±{margin} mm). Compared with the dashed circle, along a slant line towards the satellite: not how far it rose or fell.",
  ],
  stillRate: [
    "Aquí no se distingue una tendencia anual hacia el satélite ni en contra: no supera claramente el margen de ±{margin} mm por año. El suelo puede haberse movido durante el año: mira la curva, aunque un salto brusco puede no verse en ella. No significa que esté quieto.",
    "No yearly trend towards or away from the satellite can be told apart here: it does not clearly exceed the margin of ±{margin} mm per year. The ground may have moved during the year: look at the curve, though a sudden jump may not show there. It does not mean the ground is still.",
  ],
  towardRate: [
    "Aquí el suelo se acerca al satélite {mm} mm por año (margen: ±{margin} mm por año). Comparado con el círculo punteado, y en diagonal hacia el satélite: no es cuánto sube. Es un promedio: no distingue un movimiento parejo de un salto brusco de una sola vez. Mira la curva, aunque un salto también puede no verse en ella.",
    "Here the ground is coming {mm} mm per year closer to the satellite (margin: ±{margin} mm per year). Compared with the dashed circle, along a slant line towards the satellite: not how fast it rises. It is an average: it cannot tell a steady movement from one sudden jump. Look at the curve, though a jump may not show there either.",
  ],
  awayRate: [
    "Aquí el suelo se aleja del satélite {mm} mm por año (margen: ±{margin} mm por año). Comparado con el círculo punteado, y en diagonal desde el satélite: no es cuánto se hunde. Es un promedio: no distingue un movimiento parejo de un salto brusco de una sola vez. Mira la curva, aunque un salto también puede no verse en ella.",
    "Here the ground is moving {mm} mm per year away from the satellite (margin: ±{margin} mm per year). Compared with the dashed circle, along a slant line from the satellite: not how fast it sinks. It is an average: it cannot tell a steady movement from one sudden jump. Look at the curve, though a jump may not show there either.",
  ],
  rateKey: [
    "Azul: se aleja del satélite. Rojizo: se acerca, siempre en diagonal. Color más fuerte: {mm} mm por año hacia el satélite o desde él (margen: hasta ±{margin} mm por año; probado solo en simulación: con imágenes reales será peor). Es un promedio: un salto brusco de una sola vez también puede verse como un ritmo.",
    "Blue: moving away from the satellite. Rust: coming closer, always along the slant. Strongest colour: {mm} mm per year towards or away from the satellite (margin: up to ±{margin} mm per year; only tested in simulation: with real images it will be worse). It is an average: one sudden jump can also show as a rate.",
  ],
  rateMarginNote: [
    "Este margen se probó solo en simulación, con una pasada cada 12 días: el valor verdadero quedó dentro al menos 92 de cada 100 veces si el suelo sube y baja suavemente una vez al año (una onda sinusoidal). Con otro vaivén, aunque se repita igual cada año, en un ensayo bajó a 74 de cada 100. Con imágenes reales será peor; si la humedad del aire cambia de a poco, puede acertar bastante menos.",
    "This margin has only been tested in simulation, with a pass every 12 days: the true value fell inside at least 92 times in 100 if the ground rises and falls smoothly once a year (a sine wave). With another swing, even one that repeats the same every year, one trial gave 74 in 100. With real images it will be worse; if the moisture in the air changes slowly, it can be right much less often.",
  ],
  spanUnknown: [
    "Del día {from} al {to} no se sabe: falta la medición en una de las dos fechas. No significa que el suelo esté quieto. Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
    "From day {from} to {to} it is unknown: one of the two dates has no measurement. It does not mean the ground is still. If you see new or widening cracks, believe the cracks, not this map.",
  ],
  spanStill: [
    "Del día {from} al {to}, la diferencia medida no supera claramente el margen, que es de al menos ±{margin} mm y puede ser mayor: no se puede asegurar que se haya movido. No significa que esté quieto. Un hundimiento brusco entre dos pasadas también puede verse así. Es en diagonal: no es cuánto subió ni cuánto se hundió el suelo. Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
    "From day {from} to {to}, the difference measured does not clearly exceed the margin, which is at least ±{margin} mm and may be larger: it cannot be said for sure that it moved. It does not mean the ground is still. A sudden subsidence between two passes can also look like this. That is along a slanted line: not how far the ground rose or sank. If you see new or widening cracks, believe the cracks, not this map.",
  ],
  spanDiff: [
    "Del día {from} al {to}, la diferencia medida en este punto es de {mm} mm en la línea al satélite (margen: al menos ±{margin} mm, y puede ser mayor). Por eso no se puede asegurar que se haya movido. Es en diagonal: no es cuánto subió ni cuánto se hundió el suelo. Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
    "From day {from} to {to}, the difference measured at this point is {mm} mm along the line to the satellite (margin: at least ±{margin} mm, and it may be larger). So it cannot be said for sure that it moved. That is along a slanted line: not how far the ground rose or sank. If you see new or widening cracks, believe the cracks, not this map.",
  ],
  season: [
    "El margen del ritmo anual contuvo el valor verdadero al menos 92 de cada 100 veces en simulaciones donde el suelo sube y baja suavemente una vez al año (una onda sinusoidal). Con otro vaivén, aunque se repita igual cada año, en un ensayo bajó a 74 de cada 100.",
    "The margin of the yearly rate held the true value at least 92 times in 100 in simulations where the ground rises and falls smoothly once a year (a sine wave). With another swing, even one that repeats the same every year, one trial gave 74 in 100.",
  ],
  suddenExample: [
    "Ejemplo, en una simulación: un hundimiento de 6,7 cm se vio como 1,1 cm (medidos en la línea de vista del satélite, en diagonal). Si ves grietas nuevas o que se ensanchan, créeles a las grietas y no a este mapa.",
    "Example, in a simulation: a subsidence of 6.7 cm showed as 1.1 cm (measured along the satellite's line of sight, at a slant). If you see new or widening cracks, believe the cracks, not this map.",
  ],
  officialExamples: [
    "Algunos ejemplos son suelo que se desliza o se hunde, grietas nuevas o que se ensanchan en el suelo o en cualquier construcción, árboles, postes o muros que empiezan a inclinarse, un estruendo cerca de un cauce o agua que se enturbia, sube o baja de golpe. Aléjate ya de toda quebrada o cauce, aunque esté seco, y no lo cruces a pie ni en vehículo, ni siquiera por un puente. Si en ese momento una autoridad te indica por dónde salir, sigue esa indicación.",
    "Examples include ground sliding or sinking, new or widening cracks in the ground or in any structure, trees, poles or walls starting to lean, a loud rumble near a watercourse, or water suddenly turning muddy, rising or falling. Move away now from any ravine or watercourse, even a dry one, and do not cross it on foot or in a vehicle, not even by a bridge. If at that moment the authorities tell you which way to leave, follow their directions.",
  ],
  near: [
    "Si vives cerca de un relave o de una ladera",
    "If you live near a tailings deposit or a slope",
  ],
};
/** The names of the figures of those that have any, in the order the page gives them. */
const FIGURES = {
  still: ["{margin}"],
  toward: ["{mm}", "{margin}"],
  stillRate: ["{margin}"],
  towardRate: ["{mm}", "{margin}"],
  awayRate: ["{mm}", "{margin}"],
  rateKey: ["{mm}", "{margin}"],
  spanUnknown: ["{from}", "{to}"],
  spanStill: ["{from}", "{to}", "{margin}"],
  spanDiff: ["{from}", "{to}", "{mm}", "{margin}"],
};

for (const [key, said] of Object.entries(SENTENCES)) {
  test(`${key} is said letter by letter in both languages`, () => {
    ["es", "en"].forEach((lang, i) => {
      const text = TEXT[lang][key];
      assert.equal(typeof text === "function" ? text(...FIGURES[key]) : text, said[i], lang);
    });
  });
}
