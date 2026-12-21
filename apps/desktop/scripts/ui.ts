#!/usr/bin/env bun
// What the app's pages take from the design system (packages/ui) and the dictionaries (packages/i18n). The pages are plain
// HTML with no bundler, and the app builds without Bun, so the result is committed:
//   bun apps/desktop/scripts/ui.ts     writes ui/gen; run it after changing either package
// scripts/ui.test.ts fails when ui/gen isn't what this would write.
import { DICTS, TAGS } from "../../../packages/i18n/src/index";
import { ICONS } from "../../../packages/ui/src/icons";
import { FACES, margo } from "../../../packages/ui/src/margo";
import { mark } from "../../../packages/ui/src/mark";

const ROOT = new URL("../../../", import.meta.url);
const OUT = new URL("../ui/gen/", import.meta.url);
const text = (p: string) => Bun.file(new URL(p, ROOT)).text();
const from = (p: string) => `/* Made by scripts/ui.ts from ${p}: change it there. */\n`;

/** The texts this app uses: its own sections of the dictionary, and the few everything shares. */
const SHARED = ["close", "add", "remove", "copy", "copied", "loading", "sign_in", "sign_out", "language", "language_system", "undo", "back", "margo", "err_generic", "mistake", "better", "p_times_one", "p_times_other"];
const strings = Object.fromEntries(Object.entries(DICTS).map(([l, d]) => [l, Object.fromEntries(Object.entries(d).filter(([k]) => /^[cdswm]_/.test(k) || SHARED.includes(k)))]));

const FONTS = ["latin", "latin-ext"];
const family = "packages/ui/node_modules/@fontsource-variable/instrument-sans";
const faces = [...(await text(`${family}/index.css`)).matchAll(/\/\* instrument-sans-([\w-]+)-wght-normal \*\/\s*(@font-face \{[^}]*\})/g)].filter((m) => FONTS.includes(m[1]!));

export const files: Record<string, string | Uint8Array> = {
  "design.css": from("packages/ui") + faces.map((m) => m[2]!.replace("Instrument Sans Variable", "Instrument Sans").replace("./files/", "./").replace("swap", "block")).join("\n") + "\n"
    + (await text("packages/ui/src/tokens.css")) + (await text("packages/ui/src/components.css")),
  "strings.js": `window.STRINGS = ${JSON.stringify(strings, null, 1)};\n`,
  "shapes.js": `${from("packages/ui")}window.MARGO = ${JSON.stringify(Object.fromEntries(FACES.slice(0, 6).map((f) => [f, margo(f)])), null, 1)};\nwindow.MARK = ${JSON.stringify(mark())};\nwindow.ICONS = ${JSON.stringify(ICONS, null, 1)};\nwindow.TAGS = ${JSON.stringify(TAGS)};\n`,
  "LICENSE-Instrument-Sans.txt": await text(`${family}/LICENSE`),
};
for (const f of FONTS) files[`instrument-sans-${f}-wght-normal.woff2`] = new Uint8Array(await Bun.file(new URL(`${family}/files/instrument-sans-${f}-wght-normal.woff2`, ROOT)).arrayBuffer());

if (import.meta.main) for (const [name, data] of Object.entries(files)) await Bun.write(new URL(name, OUT), data);
