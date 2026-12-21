import { expect, test } from "bun:test";
import { diff } from "./diff";
import { FACES, margo } from "./margo";

const css = await Bun.file(new URL("./tokens.css", import.meta.url)).text();
const block = (from: number) => Object.fromEntries([...css.slice(from, css.indexOf("color-scheme", from)).matchAll(/--([\w-]+): ([^;]+);/g)].map((m) => [m[1]!, m[2]!]));
const light = block(css.indexOf(':root, [data-theme="light"]')), system = block(css.indexOf(":root:not(")), dark = block(css.lastIndexOf('[data-theme="dark"]'));
const lum = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)) as [number, number, number];
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((m, n) => n - m) as [number, number]; return (x + 0.05) / (y + 0.05); };

test("the dark theme is the same by the system's choice and by ours, and has every token of the light one", () => {
  expect(system).toEqual(dark);
  expect(Object.keys(dark)).toEqual(Object.keys(light));
});

test("every text can be read on what it sits on, in both themes", () => {
  const on: Record<string, string[]> = Object.fromEntries(["text", "text-2", "text-3"].map((t) => [t, ["bg", "surface", "surface-2", "float"]]));
  Object.assign(on, { "on-primary": ["primary", "primary-hover"], "on-badge": ["badge"] });
  for (const c of ["red", "blue", "ok"]) on[c] = ["bg", "surface", "float", `${c}-soft`];
  for (const theme of [light, dark]) for (const [ink, grounds] of Object.entries(on)) for (const g of grounds)
    expect(contrast(theme[ink]!, theme[g]!), `${ink} on ${g}`).toBeGreaterThanOrEqual(4.5);
});

test("ink can be read on every colour field, and white on Margô", () => {
  const fixed = Object.fromEntries([...css.slice(0, css.indexOf(':root, [data-theme="light"]')).matchAll(/--(\w+): (#\w{6})/g)].map((m) => [m[1]!, m[2]!]));
  for (const f of ["pink", "sky", "mint", "sun", "lilac"]) expect(contrast(fixed.ink!, fixed[f]!), f).toBeGreaterThanOrEqual(4.5);
  expect(contrast("#FFFFFF", fixed.margo!)).toBeGreaterThanOrEqual(4.5);
});

test("Margô has a face for each state, none alike, and a name for who can't see her", () => {
  expect(new Set(FACES.map((f) => margo(f).replace(`margo ${f}`, ""))).size).toBe(FACES.length);
  expect(margo("good", "Margô: tudo certo")).toContain('aria-label="Margô: tudo certo"');
  expect(margo("good")).toContain('aria-hidden="true"');
});

test("one changed word reads inline; more, the whole phrase", () => {
  expect(diff("depend of", "depend on")).toEqual({ whole: false, before: "depend ", gone: "of", came: "on", after: "" });
  expect(diff("I'm agree", "I agree").whole).toBe(true);
  expect(diff("discuss about", "discuss")).toMatchObject({ whole: false, before: "discuss", came: "" });
});
