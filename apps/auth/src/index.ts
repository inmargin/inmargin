// The identity provider's HTTP server: better-auth under /api/auth, its discovery documents, and the few pages an
// OAuth flow needs (sign in, pick a workspace, consent). Pages are server-rendered forms: no client bundle.
import { oauthProviderAuthServerMetadata, oauthProviderOpenIdConfigMetadata } from "@better-auth/oauth-provider";
import { Hono, type Context } from "hono";
import { cors } from "hono/cors";
import { AUTH_URL, auth, pool } from "./auth";
import { ensureFirstParty } from "./first-party";
import { page } from "./page";

const app = new Hono();

// The portal exchanges codes and refreshes tokens from the browser.
const ORIGINS = (process.env.WEB_ORIGINS ?? "http://localhost:41712").split(",");
app.use("/api/auth/oauth2/*", cors({ origin: ORIGINS, allowHeaders: ["content-type", "authorization"], maxAge: 600 }));

// The landing page asks whether someone is signed in here (the session cookie: inmargin.dev and auth.inmargin.dev are
// the same site), to offer "Open the app" instead of "Sign in". Only that: no tokens, the email to greet them.
const SITE_ORIGINS = (process.env.SITE_ORIGINS ?? "http://localhost:41715").split(",");
app.use("/session", cors({ origin: SITE_ORIGINS, credentials: true, maxAge: 600 }));
app.get("/session", async (c) => {
  const s = await auth.api.getSession({ headers: c.req.raw.headers }).catch(() => null);
  c.header("cache-control", "no-store");
  return c.json(s?.user ? { signed_in: true, email: s.user.email, name: s.user.name } : { signed_in: false });
});

app.on(["GET", "POST"], "/api/auth/*", (c) => auth.handler(c.req.raw));
app.get("/.well-known/openid-configuration", (c) => oauthProviderOpenIdConfigMetadata(auth)(c.req.raw));
app.get("/.well-known/oauth-authorization-server", (c) => oauthProviderAuthServerMetadata(auth)(c.req.raw));
// The same, where RFC 8414 puts them for an issuer with a path (/api/auth): MCP clients look there.
app.get("/.well-known/oauth-authorization-server/api/auth", (c) => oauthProviderAuthServerMetadata(auth)(c.req.raw));
app.get("/.well-known/openid-configuration/api/auth", (c) => oauthProviderOpenIdConfigMetadata(auth)(c.req.raw));
app.get("/healthz", (c) => c.text("ok"));

/** Calls a better-auth endpoint as the browser would (its cookies), and passes back the cookies it sets. */
async function call(c: Context, path: string, body: unknown) {
  const res = await auth.handler(new Request(`${AUTH_URL}/api/auth${path}`, {
    method: "POST",
    headers: { "content-type": "application/json", cookie: c.req.header("cookie") ?? "", origin: AUTH_URL },
    body: JSON.stringify(body),
  }));
  for (const v of res.headers.getSetCookie()) c.header("set-cookie", v, { append: true });
  const data = (await res.json().catch(() => ({}))) as Record<string, any>;
  return { ok: res.ok, data };
}

/** Where a flow goes next: the URL better-auth answered with, or the page itself again with an error. */
const next = (c: Context, r: { ok: boolean; data: Record<string, any> }, back: string) =>
  r.ok && typeof r.data.url === "string" ? c.redirect(r.data.url)
  : r.ok ? c.redirect(back)
  : c.redirect(`${back}${back.includes("?") ? "&" : "?"}error=${encodeURIComponent(r.data.message ?? r.data.error_description ?? "failed")}`);

/** The Mac app signs in through a loopback redirect: it listens on this port only while a sign-in is in flight. */
const DESKTOP_REDIRECTS = ["http://127.0.0.1:41719/callback", "http://localhost:41719/callback"];

/** The flow's signed query, as it came. Without the `error` added by `next`: it isn't signed, and a retry would be refused. */
const query = (c: Context) => new URL(c.req.url).search.slice(1).split("&").filter((p) => !p.startsWith("error=")).join("&");

app.get("/sign-in", (c) => {
  const q = query(c);
  return c.html(page("Sign in", `
    <form method="post" action="/sign-in?${q}">
      <label>Email <input name="email" type="email" required autofocus autocomplete="email"></label>
      <label>Password <input name="password" type="password" required minlength="8" autocomplete="current-password"></label>
      <button>Sign in</button>
    </form>
    <p class="muted small after">New to InMargin? <a href="/sign-up?${q}">Create an account</a></p>`, c.req.query("error")));
});

app.post("/sign-in", async (c) => {
  const f = await c.req.parseBody();
  const r = await call(c, "/sign-in/email", { email: f.email, password: f.password, oauth_query: query(c) || undefined });
  return next(c, r, `/sign-in?${query(c)}`);
});

app.get("/sign-up", (c) => {
  const q = query(c);
  return c.html(page("Create an account", `
    <form method="post" action="/sign-up?${q}">
      <label>Name <input name="name" autofocus autocomplete="name"></label>
      <label>Email <input name="email" type="email" required autocomplete="email"></label>
      <label>Password <input name="password" type="password" required minlength="8" autocomplete="new-password"></label>
      <button>Create account</button>
    </form>
    <p class="muted small after">Already have an account? <a href="/sign-in?${q}">Sign in</a></p>`, c.req.query("error")));
});

app.post("/sign-up", async (c) => {
  const f = await c.req.parseBody();
  const r = await call(c, "/sign-up/email", { email: f.email, password: f.password, name: f.name || String(f.email).split("@")[0], oauth_query: query(c) || undefined });
  return next(c, r, `/sign-up?${query(c)}`);
});

// Ends the session here too, or the next sign-in would go straight back in as the same person. Only returns to a
// portal origin.
app.get("/sign-out", async (c) => {
  await call(c, "/sign-out", {});
  const to = c.req.query("return_to") ?? "";
  return c.redirect(ORIGINS.some((o) => to === o || to.startsWith(`${o}/`)) ? to : "/sign-in");
});

app.get("/select-workspace", async (c) => {
  const orgs = (await auth.api.listOrganizations({ headers: c.req.raw.headers })) ?? [];
  return c.html(page("Pick a workspace", `
    <form method="post" action="/select-workspace?${query(c)}">
      ${orgs.map((o: { id: string; name: string }, i: number) => `<label class="row"><input type="radio" name="workspace" value="${o.id}" ${i ? "" : "checked"}> ${esc(o.name)}</label>`).join("")}
      <button>Continue</button>
    </form>`, c.req.query("error")));
});

app.post("/select-workspace", async (c) => {
  const f = await c.req.parseBody();
  const set = await call(c, "/organization/set-active", { organizationId: f.workspace });
  if (!set.ok) return next(c, set, `/select-workspace?${query(c)}`);
  return next(c, await call(c, "/oauth2/continue", { postLogin: true, oauth_query: query(c) }), `/select-workspace?${query(c)}`);
});

/** What each scope lets an app do, in its user's words. `openid` and `profile` read as one line. */
const CONSENT: Record<string, string> = {
  profile: "Know your name and email",
  check: "Check and rewrite what you write (not stored)",
  "memory:read": "Read your writing memory: what you wrote and your mistakes",
  "memory:write": "Add what you write to your memory",
  offline_access: "Stay signed in until you sign out",
};

app.get("/consent", async (c) => {
  const asked = new Set((c.req.query("scope") ?? "").split(" ").filter(Boolean));
  if (asked.has("openid")) asked.add("profile");
  const lines = Object.keys(CONSENT).filter((s) => asked.delete(s)).map((s) => CONSENT[s]!);
  lines.push(...[...asked].filter((s) => s !== "openid"));   // a scope this page has no words for: as it is
  // The name the client registered with (e.g. "InMargin for Mac"), not its id; who is signing in, and to which workspace.
  const id = c.req.query("client_id");
  const name = id && (await pool.query<{ name: string | null }>(`SELECT name FROM "oauthClient" WHERE "clientId" = $1`, [id])).rows[0]?.name;
  const s = await auth.api.getSession({ headers: c.req.raw.headers });
  const ws = s?.session.activeOrganizationId
    ? ((await auth.api.listOrganizations({ headers: c.req.raw.headers })) ?? []).find((o: { id: string }) => o.id === s.session.activeOrganizationId)?.name
    : undefined;
  return c.html(page("Allow access", `
    <p class="lead"><b>${esc(name || "An app")}</b> wants to use your InMargin account${ws ? ` in <b>${esc(ws)}</b>` : ""}.</p>
    ${s ? `<p class="muted small">Signed in as ${esc(s.user.email)}</p>` : ""}
    <p class="muted">It will be able to:</p>
    <ul class="perms">${lines.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>
    <form method="post" action="/consent?${query(c)}" class="buttons">
      <button name="accept" value="no" class="ghost">Deny</button><button name="accept" value="yes">Allow</button>
    </form>
    <p class="muted small">Only allow apps you trust.</p>`, c.req.query("error")));
});

app.post("/consent", async (c) => {
  const f = await c.req.parseBody();
  return next(c, await call(c, "/oauth2/consent", { accept: f.accept === "yes", oauth_query: query(c) }), `/consent?${query(c)}`);
});

const esc = (s: string) => s.replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]!);

await ensureFirstParty(pool, { id: "inmargin-desktop", name: "InMargin for Mac", type: "native", redirectUris: DESKTOP_REDIRECTS });
await ensureFirstParty(pool, { id: "inmargin-web", name: "InMargin", type: "web", redirectUris: ORIGINS.map((o) => `${o}/callback`) });

const port = Number(process.env.AUTH_PORT ?? 41710);
console.log(`auth on :${port} (issuer ${AUTH_URL})`);
export default { port, hostname: "0.0.0.0", fetch: app.fetch };
