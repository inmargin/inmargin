// The app's language: the one picked here (a cookie the sign-in pages read too, on the shared domain), else the browser's.
import { detect, isLocale, translator, type Locale, type Translator } from "@inmargin/i18n";
import { useSyncExternalStore } from "react";

const COOKIE = "inmargin_lang";
const picked = () => document.cookie.match(new RegExp(`(?:^|;\\s*)${COOKIE}=(\\w+)`))?.[1];
const read = (): Locale => { const p = picked(); return isLocale(p) ? p : detect(navigator.languages); };
/** app.example.com and auth.example.com share example.com; a bare host or an address keeps it to itself. */
const domain = () => { const h = location.hostname.split("."); return h.length > 2 && !/^\d+$/.test(h.at(-1)!) ? `; domain=.${h.slice(1).join(".")}` : ""; };

let now = translator(read());
const listeners = new Set<() => void>();
document.documentElement.lang = now.tag;

export function setLocale(l: Locale) {
  document.cookie = `${COOKIE}=${l}; path=/; max-age=31536000; samesite=lax${domain()}${location.protocol === "https:" ? "; secure" : ""}`;
  now = translator(l);
  document.documentElement.lang = now.tag;
  for (const f of listeners) f();
}
export const useT = (): Translator => useSyncExternalStore((f) => { listeners.add(f); return () => listeners.delete(f); }, () => now);
