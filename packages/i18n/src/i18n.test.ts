import { expect, test } from "bun:test";
import { detect, DICTS, LOCALES, translator, type Key } from "./index";

const marks = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort();

test("every language has every text, with the same values to fill in", () => {
  for (const l of LOCALES) {
    expect(Object.keys(DICTS[l])).toEqual(Object.keys(DICTS.en));
    for (const k of Object.keys(DICTS.en) as Key[]) {
      expect(DICTS[l][k], `${l}.${k}`).toBeTruthy();
      expect(marks(DICTS[l][k]), `${l}.${k}`).toEqual(marks(DICTS.en[k]));
    }
  }
});

test("picks the first language it has", () => {
  expect(detect(["fr-CA", "pt-PT", "en"])).toBe("pt");
  expect(detect("es-MX,es;q=0.9,en;q=0.8")).toBe("es");
  expect(detect("de")).toBe("en");
  expect(detect(null)).toBe("en");
});

test("counts, numbers and days read as each language writes them", () => {
  const [en, pt, es] = LOCALES.map(translator) as [ReturnType<typeof translator>, ReturnType<typeof translator>, ReturnType<typeof translator>];
  expect([0, 1, 2].map((n) => pt.tn("p_times", n))).toEqual(["0 vezes", "1 vez", "2 vezes"]);
  expect([en.decimal(2.34), pt.decimal(2.34)]).toEqual(["2.3", "2,3"]);
  const now = new Date(2026, 11, 19, 12);
  expect([0, 1].map((n) => pt.day(new Date(2026, 11, 19 - n), now))).toEqual(["Hoje", "Ontem"]);
  expect(en.day(new Date(2026, 11, 16), now)).toBe("Wednesday, December 16");
  expect(es.day(new Date(2025, 10, 2), now)).toBe("2 de noviembre de 2025");
  expect([pt.languageName("en"), en.languageName("und")]).toEqual(["Inglês", "Unknown"]);
});
