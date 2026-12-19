// Writes every page from the built template: dist/index.html, dist/pt/index.html, dist/pt/privacy/index.html…, and the
// sitemap with the ones search engines should have.
import { readdirSync, rmSync } from "node:fs";

const { render, PAGES, path, TAGS } = await import("./.ssr/entry-server.js");
const dist = new URL("./dist/", import.meta.url), template = await Bun.file(new URL("index.html", dist)).text();
// The text's font before the stylesheet asks for it, so the page is drawn with it from the start.
const font = readdirSync(new URL("assets/", dist)).find((f) => /^instrument-sans-latin-wght-normal-.*\.woff2$/.test(f));
if (!font) throw new Error("the text's font is not in dist/assets");
const fill = (html: string, mark: string, text: string) => { if (!html.includes(mark)) throw new Error(`index.html has no ${mark}`); return html.replace(mark, () => text); };
for (const p of PAGES) {
  const { head, body } = render(p);
  const html = [['lang="en"', `lang="${TAGS[p.locale]}"`], ["<!--head-->", `${head}\n    <link rel="preload" href="/assets/${font}" as="font" type="font/woff2" crossorigin />`], ["<!--app-->", body]].reduce((s, [m, t]) => fill(s, m!, t!), template);
  await Bun.write(new URL(`.${path(p.locale, p.kind).replace(/\/$/, "")}/index.html`, dist), html);
}
const urls = PAGES.filter((p: { kind: string }) => p.kind !== "direct").map((p: { locale: string; kind: string }) => `<url><loc>https://inmargin.dev${path(p.locale, p.kind)}</loc></url>`);
await Bun.write(new URL("sitemap.xml", dist), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${urls.join("")}</urlset>\n`);
rmSync(new URL("./.ssr", import.meta.url), { recursive: true });
console.log(`prerendered ${PAGES.length} pages`);
