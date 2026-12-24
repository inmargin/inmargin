// The identity provider's HTTP server: better-auth under /api/auth, its discovery documents, and the few pages an
// OAuth flow needs (sign in, pick a workspace, consent). Pages are server-rendered forms: no client bundle.
import { oauthProviderAuthServerMetadata, oauthProviderOpenIdConfigMetadata } from "@better-auth/oauth-provider";
import { Hono, type Context } from "hono";
import { cors } from "hono/cors";
import { AUTH_URL, auth, pool } from "./auth";
import { ensureFirstParty } from "./first-party";
import { measured, serveInternal } from "./internal";
import { translator, type Key } from "@inmargin/i18n";
import { esc, FONT, localeOf, page, rich } from "./page";
import { ensureSignupSources, HEARD, heardFrom, keepSource, platformOf, sourceOf } from "./signups";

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
app.get("/font.woff2", () => new Response(FONT, { headers: { "content-type": "font/woff2", "cache-control": "public, max-age=31536000" } }));

const lang = (c: Context) => localeOf({ cookie: c.req.header("cookie"), accept: c.req.header("accept-language") });

/** Calls a better-auth endpoint as the browser would (its cookies), and passes back the cookies it sets. */
async function call(c: Context, path: string, body: unknown) {
  const res = await auth.handler(new Request(`${AUTH_URL}/api/auth${path}`, {
    method: "POST",
    headers: {
      "content-type": "application/json", cookie: c.req.header("cookie") ?? "", origin: AUTH_URL,
      // The language the reset email is written in, and who is asking: better-auth's rate limits are per address.
      "accept-language": c.req.header("accept-language") ?? "", "x-forwarded-for": c.req.header("x-forwarded-for") ?? "",
    },
    body: JSON.stringify(body),
  }));
  for (const v of res.headers.getSetCookie()) c.header("set-cookie", v, { append: true });
  const data = (await res.json().catch(() => ({}))) as Record<string, any>;
  return { ok: res.ok, status: res.status, data };
}

/** Where a flow goes next: the URL better-auth answered with, or the page itself again with an error. */
const next = (c: Context, r: { ok: boolean; data: Record<string, any> }, back: string) =>
  r.ok && typeof r.data.url === "string" ? c.redirect(r.data.url)
  : r.ok ? c.redirect(back)
  : c.redirect(`${back}${back.includes("?") ? "&" : "?"}error=${encodeURIComponent(r.data.code ?? "failed")}`);

/** The Mac app signs in through a loopback redirect: it listens on this port only while a sign-in is in flight. */
const DESKTOP_REDIRECTS = ["http://127.0.0.1:41719/callback", "http://localhost:41719/callback"];

/** The flow's signed query, as it came. Without the `error` added by `next`: it isn't signed, and a retry would be refused. */
const query = (c: Context) => new URL(c.req.url).search.slice(1).split("&").filter((p) => !p.startsWith("error=")).join("&");

/** The same for a person signing in. It expires 10 minutes after the page opened: then the flow starts again from what the
 * app asked for, which gives a new one. */
async function liveQuery(c: Context) {
  const q = query(c), p = new URLSearchParams(q);
  if (!p.has("exp") || Number(p.get("exp")) * 1000 > Date.now() + 5_000) return q;
  for (const k of ["sig", "exp", "ba_iat", "ba_pl", "ba_param"]) p.delete(k);
  const res = await auth.handler(new Request(`${AUTH_URL}/api/auth/oauth2/authorize?${p}`, { headers: { accept: "text/html" } }));
  const to = new URL(res.headers.get("location") ?? "/", AUTH_URL);
  return to.pathname === "/sign-in" ? to.search.slice(1) : q;
}

/** A password field with a button that shows what was typed. The button is outside the label, so the field is still named
 * by the label alone; `page` turns it on (it starts hidden: without a script it would do nothing). */
const password = (t: (k: Key) => string, label: Key, autocomplete: string) => `<div class="pw">
      <label>${t(label)} <input class="field" name="password" type="password" required minlength="8" autocomplete="${autocomplete}"></label>
      <button type="button" class="btn gh reveal" aria-pressed="false" data-show="${t("a_show")}" data-hide="${t("a_hide")}" hidden>${t("a_show")}</button></div>`;

app.get("/sign-in", (c) => {
  const q = esc(query(c)), l = lang(c), { t } = translator(l);
  return c.html(page(l, "a_signin", `
    <form method="post" action="/sign-in?${q}">
      <label>${t("a_email")} <input class="field" name="email" type="email" required autofocus autocomplete="email"></label>
      ${password(t, "a_password", "current-password")}
      <button class="btn pri">${t("a_signin")}</button>
    </form>
    <p class="t2 after"><a href="/forgot-password?${q}">${t("a_forgot")}</a></p>
    <p class="t2">${t("a_new")} <a href="/sign-up?${q}">${t("a_signup")}</a></p>`, c.req.query("error")));
});

app.post("/sign-in", async (c) => {
  const f = await c.req.parseBody(), q = await liveQuery(c);
  return next(c, await call(c, "/sign-in/email", { email: f.email, password: f.password, oauth_query: q || undefined }), `/sign-in?${q}`);
});

/** Asked only when nothing says where they came from, and never required. */
const heard = (t: (k: Key) => string) => `<label><span>${t("a_heard")} <span class="opt">${t("a_optional")}</span></span>
        <select class="field" name="heard"><option value="">${t("a_h_choose")}</option>${HEARD.map((h) => `<option value="${h}">${t(`a_h_${h}`)}</option>`).join("")}</select></label>`;

app.get("/sign-up", (c) => {
  const q = esc(query(c)), l = lang(c), { t } = translator(l);
  return c.html(page(l, "a_signup", `
    <form method="post" action="/sign-up?${q}">
      <label>${t("a_name")} <input class="field" name="name" autofocus autocomplete="name"></label>
      <label>${t("a_email")} <input class="field" name="email" type="email" required autocomplete="email"></label>
      ${password(t, "a_password_new", "new-password")}
      ${measured && !sourceOf(query(c)) ? heard(t) : ""}
      <button class="btn pri">${t("a_create")}</button>
    </form>
    <p class="t2 after">${t("a_have")} <a href="/sign-in?${q}">${t("a_signin")}</a></p>`, c.req.query("error")));
});

app.post("/sign-up", async (c) => {
  const f = await c.req.parseBody(), q = await liveQuery(c);
  const r = await call(c, "/sign-up/email", { email: f.email, password: f.password, name: f.name || String(f.email).split("@")[0], oauth_query: q || undefined });
  const source = sourceOf(q) ?? heardFrom(f.heard), platform = platformOf(q, c.req.header("user-agent"));
  if (r.ok && (source || platform)) {
    const { rows } = await pool.query<{ id: string }>(`SELECT id FROM "user" WHERE email = $1`, [String(f.email).toLowerCase()]);
    if (rows[0]) await keepSource(rows[0].id, source, platform).catch((e) => console.error("sign-up source:", e));
  }
  return next(c, r, `/sign-up?${q}`);
});

// "Forgot your password?": the email gets a link (better-auth's /reset-password/:token) that comes back to /reset-password
// with a token. Without the flow it started in: that lives in the tab that asked (the web app keeps its PKCE verifier per
// tab), and the email is often opened in another. With the new password set, the app is opened and signs in afresh.

/** Back to signing in: the flow this came from, or the app when there is none (the sign-in page alone goes nowhere). */
const signInHref = (q: string) => esc(q ? `/sign-in?${q}` : ORIGINS[0]!);
app.get("/forgot-password", (c) => {
  const q = esc(query(c)), l = lang(c), { t } = translator(l);
  return c.html(page(l, "a_forgot_title", `
    <p class="t2">${t("a_forgot_help")}</p>
    <form method="post" action="/forgot-password?${q}">
      <label>${t("a_email")} <input class="field" name="email" type="email" required autofocus autocomplete="email"></label>
      <button class="btn pri">${t("a_send_link")}</button>
    </form>
    <p class="t2 after"><a href="${signInHref(query(c))}">${t("a_back")}</a></p>`, c.req.query("error")));
});

app.post("/forgot-password", async (c) => {
  const f = await c.req.parseBody(), q = query(c), email = String(f.email ?? "").trim();
  const r = await call(c, "/request-password-reset", { email, redirectTo: `${AUTH_URL}/reset-password` });
  if (!r.ok) {
    if (r.status !== 429) console.error("password reset:", r.status, r.data);
    return c.redirect(`/forgot-password?${q}${q ? "&" : ""}error=${r.status === 429 ? "TOO_MANY" : "MAIL_FAILED"}`);
  }
  const l = lang(c), { t } = translator(l);
  return c.html(page(l, "a_sent_title", `
    <p>${rich(l, "a_sent", { email })}</p>
    <p class="t2 after"><a href="${signInHref(q)}">${t("a_back")}</a></p>`));
});

app.get("/reset-password", (c) => {
  const l = lang(c), { t } = translator(l), token = c.req.query("token");
  if (!token) return c.html(page(l, "a_reset_title", `<p class="t2"><a href="/forgot-password">${t("a_forgot_title")}</a></p>`, c.req.query("error") ?? "INVALID_TOKEN"));
  return c.html(page(l, "a_reset_title", `
    <form method="post" action="/reset-password">
      <input type="hidden" name="token" value="${esc(token)}">
      ${password(t, "a_password_new", "new-password")}
      <button class="btn pri">${t("a_save_password")}</button>
    </form>`, c.req.query("error")));
});

app.post("/reset-password", async (c) => {
  const f = await c.req.parseBody(), token = String(f.token ?? "");
  const r = await call(c, "/reset-password", { newPassword: f.password, token });
  const l = lang(c), { t } = translator(l);
  if (r.ok) return c.html(page(l, "a_changed_title", `
    <p>${t("a_changed")}</p>
    <a class="btn pri after" href="${esc(ORIGINS[0]!)}">${t("a_open")}</a>`));
  // A link that no longer works needs a new one; a password too short, another try with the same link.
  if (r.data.code === "INVALID_TOKEN") return c.redirect("/reset-password?error=INVALID_TOKEN");
  return c.redirect(`/reset-password?token=${encodeURIComponent(token)}&error=${encodeURIComponent(r.data.code ?? "failed")}`);
});

// Ends the session here too, or the next sign-in would go straight back in as the same person. Only returns to a
// portal origin.
app.get("/sign-out", async (c) => {
  await call(c, "/sign-out", {});
  const to = c.req.query("return_to") ?? "";
  return c.redirect(ORIGINS.some((o) => to === o || to.startsWith(`${o}/`)) ? to : "/sign-in");
});

app.get("/select-workspace", async (c) => {
  const orgs = (await auth.api.listOrganizations({ headers: c.req.raw.headers })) ?? [], l = lang(c), { t } = translator(l);
  return c.html(page(l, "a_workspace", `
    <form method="post" action="/select-workspace?${esc(query(c))}">
      <div class="group">${orgs.map((o: { id: string; name: string }, i: number) => `<label><input type="radio" name="workspace" value="${esc(o.id)}" ${i ? "" : "checked"}> ${esc(o.name)}</label>`).join("")}</div>
      <button class="btn pri">${t("a_continue")}</button>
    </form>`, c.req.query("error")));
});

app.post("/select-workspace", async (c) => {
  const f = await c.req.parseBody();
  const set = await call(c, "/organization/set-active", { organizationId: f.workspace });
  if (!set.ok) return next(c, set, `/select-workspace?${query(c)}`);
  return next(c, await call(c, "/oauth2/continue", { postLogin: true, oauth_query: query(c) }), `/select-workspace?${query(c)}`);
});

/** What each scope lets an app do, in its user's words. `openid` and `profile` read as one line. */
const CONSENT: Record<string, Key> = { profile: "a_s_profile", check: "a_s_check", "memory:read": "a_s_read", "memory:write": "a_s_write", offline_access: "a_s_stay" };

app.get("/consent", async (c) => {
  const l = lang(c), { t } = translator(l), asked = new Set((c.req.query("scope") ?? "").split(" ").filter(Boolean));
  if (asked.has("openid")) asked.add("profile");
  const lines = Object.keys(CONSENT).filter((s) => asked.delete(s)).map((s) => t(CONSENT[s]!));
  lines.push(...[...asked].filter((s) => s !== "openid"));   // a scope this page has no words for: as it is
  // The name the client registered with (e.g. "InMargin for Mac"), not its id; who is signing in, and to which workspace.
  const id = c.req.query("client_id");
  const app = (id && (await pool.query<{ name: string | null }>(`SELECT name FROM "oauthClient" WHERE "clientId" = $1`, [id])).rows[0]?.name) || t("a_an_app");
  const s = await auth.api.getSession({ headers: c.req.raw.headers });
  const workspace = s?.session.activeOrganizationId
    ? ((await auth.api.listOrganizations({ headers: c.req.raw.headers })) ?? []).find((o: { id: string }) => o.id === s.session.activeOrganizationId)?.name
    : undefined;
  return c.html(page(l, "a_allow_title", `
    <p>${workspace ? rich(l, "a_wants_in", { app, workspace }) : rich(l, "a_wants", { app })}</p>
    ${s ? `<p class="t2 sm">${rich(l, "a_as", { email: s.user.email })}</p>` : ""}
    <p>${t("a_able")}</p>
    <ul class="perms">${lines.map((x) => `<li>${esc(x)}</li>`).join("")}</ul>
    <form method="post" action="/consent?${esc(query(c))}" class="two">
      <button class="btn" name="accept" value="no">${t("a_deny")}</button><button class="btn pri" name="accept" value="yes">${t("a_allow")}</button>
    </form>
    <p class="t2 sm">${t("a_trust")}</p>`, c.req.query("error")));
});

app.post("/consent", async (c) => {
  const f = await c.req.parseBody();
  return next(c, await call(c, "/oauth2/consent", { accept: f.accept === "yes", oauth_query: query(c) }), `/consent?${query(c)}`);
});

await ensureSignupSources();
serveInternal();
await ensureFirstParty(pool, { id: "inmargin-desktop", name: "InMargin for Mac", type: "native", redirectUris: DESKTOP_REDIRECTS });
await ensureFirstParty(pool, { id: "inmargin-web", name: "InMargin", type: "web", redirectUris: ORIGINS.map((o) => `${o}/callback`) });

const port = Number(process.env.AUTH_PORT ?? 41710);
console.log(`auth on :${port} (issuer ${AUTH_URL})`);
export default { port, hostname: "0.0.0.0", fetch: app.fetch };
