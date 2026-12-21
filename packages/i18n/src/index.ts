// The interface in English, Portuguese (Brazil) and Spanish: one dictionary per language with the same keys, plurals,
// dates and numbers through Intl, and a guess from the browser's or the system's languages. The language of the
// interface has nothing to do with the one a person writes in.
import { en } from "./en";
import { es } from "./es";
import { pt } from "./pt";

export type Key = keyof typeof en;
export const LOCALES = ["en", "pt", "es"] as const;
export type Locale = (typeof LOCALES)[number];
export const LOCALE_NAMES: Record<Locale, string> = { en: "English", pt: "Português", es: "Español" };
/** What Intl and <html lang> get. Spanish for Latin America, without a country. */
export const TAGS: Record<Locale, string> = { en: "en-US", pt: "pt-BR", es: "es-419" };
export const DICTS: Record<Locale, Record<Key, string>> = { en, pt, es };

type Base<K> = K extends `${infer B}_one` ? B : never;
/** Keys with plural forms (key_one, key_other), for tn. */
export type PluralKey = Base<Key>;
export type Vars = Record<string, string | number>;
export const isLocale = (v: unknown): v is Locale => LOCALES.includes(v as Locale);

/** The first supported language of a list like navigator.languages, or of an Accept-Language header. */
export function detect(prefs: readonly string[] | string | null | undefined, fallback: Locale = "en"): Locale {
  const list = typeof prefs === "string" ? prefs.split(",").map((p) => p.split(";")[0]!.trim()) : prefs ?? [];
  return list.map((p) => p.slice(0, 2).toLowerCase()).find(isLocale) ?? fallback;
}

export function translator(locale: Locale) {
  const dict = DICTS[locale], tag = TAGS[locale], rules = new Intl.PluralRules(tag);
  const fill = (s: string, vars?: Vars) => (vars ? s.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m)) : s);
  const t = (key: Key, vars?: Vars) => fill(dict[key], vars);
  const int = new Intl.NumberFormat(tag), one = new Intl.NumberFormat(tag, { maximumFractionDigits: 1 });
  const fmt = (o: Intl.DateTimeFormatOptions) => { const f = new Intl.DateTimeFormat(tag, o); return (d: Date | string) => f.format(new Date(d)); };
  const short = fmt({ day: "numeric", month: "short" }), long = fmt({ day: "numeric", month: "long", year: "numeric" }), weekday = fmt({ weekday: "long", day: "numeric", month: "long" });
  const near = new Intl.RelativeTimeFormat(tag, { numeric: "auto" }), names = new Intl.DisplayNames([tag], { type: "language" });
  const capital = (s: string) => s.charAt(0).toLocaleUpperCase(tag) + s.slice(1);
  return {
    locale, tag, t, capital,
    /** A text that depends on a count. Zero is plural in the three languages, though Intl calls it "one" in Portuguese. */
    tn: (key: PluralKey, count: number, vars?: Vars) => fill(dict[`${key}_${count !== 0 && rules.select(count) === "one" ? "one" : "other"}` as Key], { count: int.format(count), ...vars }),
    int: (n: number) => int.format(n),
    /** 2.3 → "2,3" in Portuguese */
    decimal: (n: number) => one.format(n),
    time: fmt({ hour: "numeric", minute: "2-digit" }),
    /** Nov 2, 2 de nov. */
    short,
    /** Today, yesterday, the weekday in the last week, then the date. */
    day: (d: Date | string, now = new Date()) => {
      const at = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime(), x = new Date(d), days = Math.round((at(now) - at(x)) / 864e5);
      return capital(days === 0 || days === 1 ? near.format(-days, "day") : days < 7 && days > 0 ? weekday(x) : x.getFullYear() === now.getFullYear() ? fmt({ day: "numeric", month: "long" })(x) : long(x));
    },
    /** "pt" → "Portuguese", "Português" */
    languageName: (code: string | null | undefined) => {
      if (!code || code === "und") return t("p_unknown");
      try { return capital(names.of(code) ?? code); } catch { return code; }
    },
  };
}
export type Translator = ReturnType<typeof translator>;
