// The resource server. Every route comes from @inmargin/contract; this file only implements them.
import { OpenAPIHono } from "@hono/zod-openapi";
import * as checker from "@inmargin/checker";
import { document, routes } from "@inmargin/contract";
import { connect, dictionaryOf, ownTexts } from "@inmargin/db";
import { Queue } from "bullmq";
import { cors } from "hono/cors";
import { HTTPException } from "hono/http-exception";
import IORedis from "ioredis";
import { mountDictionary } from "./dictionary";
import { healthz } from "./health";
import { quota } from "./quota";
import { authenticate, requireScopes, type Env } from "./auth";
import { mountMemory } from "./memory";

const env = (k: string, d?: string) => process.env[k] ?? d ?? (() => { throw new Error(`${k} is not set`); })();
const AUTH_URL = env("AUTH_URL", "http://localhost:41710");
const API_URL = env("API_URL", "http://localhost:41711");
/** Tokens issued for the API, or for the MCP server (apps/mcp), which calls the API with its caller's token. */
const AUDIENCES = [API_URL, ...(process.env.MCP_URL ? [`${process.env.MCP_URL}/mcp`] : [])];
const db = connect(env("DATABASE_URL"));
const redis = new IORedis(env("REDIS_URL", "redis://localhost:41721"), { maxRetriesPerRequest: null });
const queue = new Queue("samples", { connection: redis });
// Browser clients (a portal) call the API directly with a Bearer token.
const ORIGINS = env("WEB_ORIGINS", "http://localhost:41712").split(",");

const app = new OpenAPIHono<Env>({
  defaultHook: (r, c) => (r.success ? undefined : c.json({ error: "invalid_request", message: r.error.message }, 400)),
});

app.use("*", cors({ origin: ORIGINS, allowHeaders: ["authorization", "content-type"], exposeHeaders: ["www-authenticate"], maxAge: 600 }));
app.get("/healthz", healthz);
app.get("/v1/openapi.json", (c) => c.json(document(AUTH_URL, API_URL)));
app.use("/v1/*", async (c, next) => (c.req.path === "/v1/openapi.json" ? next() : authenticate({ authUrl: AUTH_URL, audience: AUDIENCES })(c, next)));
for (const r of Object.values(routes)) app.on(r.method.toUpperCase(), r.path.replace(/{(\w+)}/g, ":$1"), requireScopes(r["x-scopes"]));

app.openapi(routes.getMe, (c) => {
  const a = c.get("actor");
  return c.json({ subject: a.subject, workspace: a.workspace, scopes: [...a.scopes], client: a.client }, 200);
});

const unavailable = (e: unknown) => {
  if (e instanceof checker.LlmError) {
    console.error("model:", e.message.slice(0, 200));   // what the provider said, never the text
    return Response.json({ error: "unavailable", message: e.message }, { status: 503 });
  }
  throw e;
};

app.use("/v1/check", quota(redis));
app.use("/v1/rewrite", quota(redis));
app.use("/v1/reply", quota(redis));

app.openapi(routes.check, async (c) => {
  if (!checker.enabled) return c.json({ error: "unavailable", message: "no language model is configured" }, 503);
  try {
    return c.json(await checker.check({ ...c.req.valid("json"), dictionary: await dictionaryOf(db, c.get("actor").workspace) }), 200);
  } catch (e) {
    return unavailable(e) as never;
  }
});

app.openapi(routes.rewrite, async (c) => {
  if (!checker.enabled) return c.json({ error: "unavailable", message: "no language model is configured" }, 503);
  try {
    return c.json(await checker.rewrite({ ...c.req.valid("json"), dictionary: await dictionaryOf(db, c.get("actor").workspace) }), 200);
  } catch (e) {
    return unavailable(e) as never;
  }
});

app.openapi(routes.reply, async (c) => {
  if (!checker.enabled) return c.json({ error: "unavailable", message: "no language model is configured" }, 503);
  const { workspace, subject, scopes } = c.get("actor");
  try {
    const own = scopes.has("memory:read") ? await ownTexts(db, workspace, subject) : [];
    return c.json(await checker.reply({ ...c.req.valid("json"), own, dictionary: await dictionaryOf(db, workspace) }), 200);
  } catch (e) {
    return unavailable(e) as never;
  }
});

mountDictionary(app, db);
mountMemory(app, db, queue, redis);

app.onError((e, c) => (e instanceof HTTPException ? e.getResponse() : (console.error(e), c.json({ error: "server_error", message: "unexpected error" }, 500))));

const port = Number(process.env.API_PORT ?? 41711);
console.log(`api on :${port} (auth ${AUTH_URL}, audience ${API_URL}, model ${checker.FAKE_LABEL})`);
export default { port, hostname: "0.0.0.0", fetch: app.fetch };
