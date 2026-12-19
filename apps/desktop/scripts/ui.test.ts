import { expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { files } from "./ui";

const UI = join(import.meta.dir, "../ui");
const pages = readdirSync(UI).filter((f) => /\.(html|js)$/.test(f)).map((f) => [f, readFileSync(join(UI, f), "utf8")] as const);

test("ui/gen is what packages/ui and packages/i18n make now (if not: bun apps/desktop/scripts/ui.ts)", () => {
  expect(readdirSync(join(UI, "gen")).sort()).toEqual(Object.keys(files).sort());
  for (const [name, data] of Object.entries(files)) expect(readFileSync(join(UI, "gen", name)).equals(Buffer.from(data)), name).toBe(true);
});

test("every text the pages ask for exists", () => {
  const strings = JSON.parse(files["strings.js"]!.toString().replace(/^window\.STRINGS = /, "").replace(/;\s*$/, "")).en as Record<string, string>;
  const all = pages.map(([, s]) => s).join("\n");
  const asked = [...all.matchAll(/\bt\("([\w-]+)"|data-(?:t|label|ph)="(\w+)"/g)].map((m) => (m[1] ?? m[2])!);
  expect(asked.length).toBeGreaterThan(80);
  expect([...new Set(asked.filter((k) => !(k in strings)))]).toEqual([]);
  for (const [, k] of all.matchAll(/\btn\("(\w+)"/g)) expect(`${k}_other` in strings, k).toBe(true);
});

test("no inline style: the pages' security policy drops them silently", () => {
  for (const [name, s] of pages) expect(s.includes(" style=\""), name).toBe(false);
});
