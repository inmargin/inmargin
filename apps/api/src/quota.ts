// A daily limit on what costs money: each check and rewrite calls the language model, and so does the worker's check
// of a sample sent without issues. Counted per user (the token's subject) per UTC day in Redis. CHECK_DAILY_LIMIT
// unset or 0 = no limit (the default, for self-hosting); QUOTA_EXEMPT lists user ids with no limit (the server's own
// people).
import type { MiddlewareHandler } from "hono";
import type IORedis from "ioredis";
import type { Env } from "./auth";

const LIMIT = Number(process.env.CHECK_DAILY_LIMIT ?? 0);
const EXEMPT = new Set((process.env.QUOTA_EXEMPT ?? "").split(",").map((s) => s.trim()).filter(Boolean));
const DAY_TTL = 2 * 86_400;

export type Budget = { ok: boolean; limit?: number; remaining?: number };

// One step in Redis: the balance is read, debited and, for a request that may be retried, the confirmed reservation
// recorded, all at once. Concurrent calls for the same reservation take one check between them; none is told yes
// while the day's checks are used up.
//   KEYS[1] the user's day counter, KEYS[2] (optional) the reservation; ARGV limit, ttl → {ok, used}
const TAKE = `
if KEYS[2] and redis.call('EXISTS', KEYS[2]) == 1 then return {1, -1} end
local used = tonumber(redis.call('GET', KEYS[1]) or '0')
if used >= tonumber(ARGV[1]) then return {0, used} end
used = redis.call('INCR', KEYS[1])
if used == 1 then redis.call('EXPIRE', KEYS[1], ARGV[2]) end
if KEYS[2] then redis.call('SET', KEYS[2], '1', 'EX', ARGV[2]) end
return {1, used}`;

/** Takes one check from `who`'s day. With `once`, the key of a reservation (a sample's check), a second call takes
 * nothing and answers yes, as the first did; a refused call records nothing, so a later one can still get it. */
export async function reserve(redis: IORedis, who: string, once?: string): Promise<Budget> {
  if (!LIMIT || EXEMPT.has(who)) return { ok: true };
  const day = new Date().toISOString().slice(0, 10);
  const keys = [`quota:${who}:${day}`, ...(once ? [`quota:once:${once}`] : [])];
  const [ok, used] = (await redis.eval(TAKE, keys.length, ...keys, LIMIT, DAY_TTL)) as [number, number];
  if (!ok) return { ok: false, limit: LIMIT, remaining: 0 };
  return { ok: true, limit: LIMIT, remaining: used < 0 ? undefined : LIMIT - used };
}

export function quota(redis: IORedis): MiddlewareHandler<Env> {
  return async (c, next) => {
    const b = await reserve(redis, c.get("actor").subject);
    if (b.limit !== undefined) {
      c.header("x-quota-limit", String(b.limit));
      c.header("x-quota-remaining", String(b.remaining ?? 0));
    }
    if (!b.ok) {
      return c.json({ error: "quota_exceeded", message: `You used today's ${LIMIT} checks. They come back at midnight UTC.` }, 429);
    }
    return next();
  };
}
