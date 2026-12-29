import type { Lang } from "./scene";

const KEY = "suelovivo-lang";
const known = (v: string | null): Lang | undefined => (v === "es" || v === "en" ? v : undefined);

/** The language asked for in the address, chosen before, or the browser's. */
export function firstLang(): Lang {
  const asked = known(new URLSearchParams(location.search).get("lang"));
  if (asked) return asked;
  try {
    const kept = known(localStorage.getItem(KEY));
    if (kept) return kept;
  } catch {
    // Storage blocked: nothing was remembered.
  }
  return navigator.language.startsWith("es") ? "es" : "en";
}

/** Remembers a choice on this device only; nothing is sent anywhere. */
export function keepLang(lang: Lang): void {
  try {
    localStorage.setItem(KEY, lang);
  } catch {
    // Storage blocked: the choice lasts while the page is open.
  }
  // An old ?lang= would override the choice on reload.
  if (location.search) history.replaceState(null, "", location.pathname);
}
