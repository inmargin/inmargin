// Draws public/og-<locale>.png (the link previews) and public/apple-touch-icon.png from the page's own words and Margo.
// Run it after a build when either changes, and commit what it writes:  CHROMIUM=/path/to/chromium bun images.tsx
import { LOCALES, TAGS } from "@inmargin/i18n";
import { Logo, Margo, TILE } from "@inmargin/ui";
import { mkdirSync, readdirSync, rmSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { CONTENT } from "./src/content";

const dir = new URL("./", import.meta.url).pathname, css = readdirSync(`${dir}dist/assets`).find((f) => f.endsWith(".css"));
const pages = new Map<string, [number, number, string]>();
for (const l of LOCALES) {
  const c = CONTENT[l];
  pages.set(`og-${l}`, [1200, 630, `<html lang="${TAGS[l]}" data-theme="light"><link rel="stylesheet" href="/assets/${css}"><style>
    body{width:1200px;height:630px;overflow:hidden;background:var(--pink);color:var(--ink);position:relative;--red:var(--margo)}*{animation:none!important}
    body>*{position:absolute}.logo{left:64px;top:54px;font-size:38px}h1{left:64px;top:150px;width:760px;max-width:none;font-size:104px}p{left:64px;bottom:58px;font-size:30px;font-weight:500}
    .peek{right:96px;bottom:0;height:500px;padding:0;overflow:visible}</style><body>${renderToStaticMarkup(<><Logo /><h1>{c.h}</h1><p>{c.free}</p><Margo face="look" /></>)}`]);
}
pages.set("apple-touch-icon", [180, 180, `<style>body{margin:0}svg{display:block;width:180px}</style><svg viewBox="0 0 64 64">${TILE.replace('rx="15" ', "")}</svg>`]);

const server = Bun.serve({ port: 0, hostname: "127.0.0.1", fetch: (req) => {
  const path = new URL(req.url).pathname, page = pages.get(path.slice(1));
  return page ? new Response(`<!doctype html><meta charset="utf-8">${page[2]}`, { headers: { "content-type": "text/html" } }) : new Response(Bun.file(`${dir}dist${path}`));
} });
// Beside the page, not in /tmp: a sandboxed Chromium writes only under the home folder.
const out = `${dir}.shots`;
mkdirSync(out, { recursive: true });
for (const [name, [w, h]] of pages) {
  const p = Bun.spawn([process.env.CHROMIUM ?? "chromium", "--headless=new", "--no-sandbox", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1", "--virtual-time-budget=3000", `--window-size=${w},${h}`, `--screenshot=${out}/${name}.png`, `http://127.0.0.1:${server.port}/${name}`], { stdout: "ignore", stderr: "ignore" });
  await p.exited;
  await Bun.write(`${dir}public/${name}.png`, Bun.file(`${out}/${name}.png`));
}
rmSync(out, { recursive: true });
server.stop(true);
