// The landing page in production: the prerendered files in dist/. Hashed assets are cached for a year; the pages never.
const DIST = new URL("./dist/", import.meta.url).pathname;
const PAGES = new Set(["", "pt", "es"].flatMap((l) => ["", "direct", "privacy"].map((k) => `/${[l, k].filter(Boolean).join("/")}`)));
const port = Number(process.env.SITE_PORT ?? 41715);

Bun.serve({
  port,
  hostname: "0.0.0.0",
  async fetch(req) {
    const { pathname, search } = new URL(req.url), path = decodeURIComponent(pathname);
    if (path === "/healthz") return new Response("ok");
    if (PAGES.has(path)) return new Response(Bun.file(`${DIST}${path.slice(1)}/index.html`), { headers: { "content-type": "text/html; charset=utf-8", "cache-control": "no-cache" } });
    // One address per page: /pt/ is /pt, and the files behind them aren't pages of their own.
    if (PAGES.has(path.replace(/\/$/, ""))) return new Response(null, { status: 301, headers: { location: path.slice(0, -1) + search } });
    if (!path.includes("..") && !path.endsWith(".html")) {
      const f = Bun.file(DIST + path.slice(1));
      if (await f.exists()) {
        const immutable = path.startsWith("/assets/");
        return new Response(f, { headers: { "cache-control": immutable ? "public, max-age=31536000, immutable" : "public, max-age=3600" } });
      }
    }
    // An unknown path is a 404, not a redirect home: crawlers index nothing that isn't there.
    return new Response("Not found", { status: 404, headers: { "content-type": "text/plain; charset=utf-8" } });
  },
});
console.log(`site on :${port}`);
