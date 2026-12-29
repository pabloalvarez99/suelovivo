import type { Lang } from "./scene";
import { TEXT } from "./text";

const es = {
  title: "Cómo sabe un satélite que el suelo se mueve",
  scenes: [
    "1. El satélite manda una onda de radar en diagonal y anota cómo vuelve (línea punteada).",
    "2. Pasan los días y el suelo baja unos milímetros. Aquí está dibujado muchísimo más grande.",
    "3. El satélite vuelve a pasar. La onda recorre otro camino y llega corrida (línea rojiza).",
    "4. Ese corrimiento se pinta de color, punto por punto. Visto desde arriba salen anillos.",
  ],
  play: "Reproducir",
  pause: "Pausar",
  clock: "Momento de la animación",
  still: "Ver sin movimiento",
  animated: "Ver la animación",
  cannotTitle: "Lo que no puede saber",
  cannotSlant: "Solo mide acercarse o alejarse del satélite, en diagonal. No es exactamente cuánto bajó o subió el suelo.",
  cannotNoise: "Donde hay vegetación, nieve u obras la señal se vuelve ruido. Ahí no se sabe, y el mapa lo muestra rayado.",
  cannotFuture: "Muestra lo que ya pasó, con un margen de error. No dice qué pasará después.",
  back: "Volver al mapa",
};

const en: typeof es = {
  title: "How a satellite knows the ground is moving",
  scenes: [
    "1. The satellite sends a radar wave down at a slant and notes how it comes back (dashed line).",
    "2. Days pass and the ground sinks a few millimetres. It is drawn far bigger here.",
    "3. The satellite passes again. The wave travels a different path and arrives shifted (rust line).",
    "4. That shift is painted as a colour, point by point. Seen from above, rings appear.",
  ],
  play: "Play",
  pause: "Pause",
  clock: "Moment in the animation",
  still: "See it without motion",
  animated: "See the animation",
  cannotTitle: "What it cannot know",
  cannotSlant: "It only measures coming closer to or moving away from the satellite, at a slant. That is not exactly how far the ground sank or rose.",
  cannotNoise: "Over vegetation, snow or earthworks the signal turns into noise. There it is unknown, and the map shows it hatched.",
  cannotFuture: "It shows what already happened, with a margin of error. It does not say what will happen next.",
  back: "Back to the map",
};

const shared = (lang: Lang) => {
  const { limits, unvalidated, official, other } = TEXT[lang];
  return { limits, unvalidated, official, other };
};

export const HOW = { es: { ...es, ...shared("es") }, en: { ...en, ...shared("en") } };
