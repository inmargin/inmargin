// Who signed up, when, from where and on what, for the worker, when whoever runs the server measures it. On a port of
// its own that the outside never reaches, and only with INTERNAL_SECRET: without one it doesn't even listen.
import { Hono } from "hono";
import { timingSafeEqual } from "node:crypto";
import { outboxFor } from "./mail";
import { signupsSince } from "./signups";

const SECRET = process.env.INTERNAL_SECRET ?? "";
const same = (a: string, b: string) => a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b));

const internal = new Hono();
internal.use("*", async (c, next) => {
  if (!SECRET || !same(c.req.header("authorization")?.match(/^Bearer ([\x20-\x7e]+)$/i)?.[1] ?? "", SECRET)) return c.json({ error: "unauthorized" }, 401);
  await next();
});
internal.get("/internal/signups", async (c) => {
  const since = new Date(c.req.query("since") ?? "");
  if (Number.isNaN(since.getTime())) return c.json({ error: "bad_request", message: "since is a date" }, 400);
  return c.json({ items: await signupsSince(since) });
});

// The emails a test server kept instead of sending them (MAIL_OUTBOX, mail.ts): how tests follow a reset link.
internal.get("/internal/outbox", (c) => c.json({ items: outboxFor(c.req.query("to") ?? "") }));

/** Whether anything reads where people came from: without it, the sign-up page doesn't ask. */
export const measured = SECRET !== "";

export function serveInternal() {
  if (SECRET) Bun.serve({ port: Number(process.env.AUTH_INTERNAL_PORT ?? 41716), hostname: "0.0.0.0", fetch: internal.fetch });
}
