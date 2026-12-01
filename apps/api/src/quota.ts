// A daily limit on what costs money: each check and rewrite calls the language model. Counted per user (the token's
// subject) per UTC day in Redis. CHECK_DAILY_LIMIT unset or 0 = no limit (the default, for self-hosting); QUOTA_EXEMPT
// lists user ids with no limit (the server's own people).
import type { MiddlewareHandler } from "hono";
import type IORedis from "ioredis";
import type { Env } from "./auth";

const LIMIT = Number(process.env.CHECK_DAILY_LIMIT ?? 0);
const EXEMPT = new Set((process.env.QUOTA_EXEMPT ?? "").split(",").map((s) => s.trim()).filter(Boolean));

export function quota(redis: IORedis): MiddlewareHandler<Env> {
  return async (c, next) => {
    const who = c.get("actor").subject;
    if (!LIMIT || EXEMPT.has(who)) return next();
    const day = new Date().toISOString().slice(0, 10);
    const key = `quota:${who}:${day}`;
    const used = await redis.incr(key);
    if (used === 1) await redis.expire(key, 2 * 86_400);
    c.header("x-quota-limit", String(LIMIT));
    c.header("x-quota-remaining", String(Math.max(0, LIMIT - used)));
    if (used > LIMIT) {
      return c.json({ error: "quota_exceeded", message: `You used today's ${LIMIT} checks. They come back at midnight UTC.` }, 429);
    }
    return next();
  };
}
