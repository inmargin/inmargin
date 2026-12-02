// Against a real Redis (REDIS_URL, the dev one by default): the reservation is one Lua step, and what matters is how
// it behaves under concurrent calls. Keys are per run and removed after.
import { afterAll, expect, test } from "bun:test";
import IORedis from "ioredis";

process.env.CHECK_DAILY_LIMIT = "2";
process.env.QUOTA_EXEMPT = "boss";
const { reserve } = await import("./quota");

const redis = new IORedis(process.env.REDIS_URL ?? "redis://localhost:41721", { lazyConnect: true, maxRetriesPerRequest: 1 });
const up = await redis.connect().then(() => true, () => false);
const run = crypto.randomUUID();
const user = (n: string) => `test-${run}-${n}`;
const day = new Date().toISOString().slice(0, 10);
const used = async (who: string) => Number((await redis.get(`quota:${who}:${day}`)) ?? 0);

afterAll(async () => {
  if (!up) return;
  const keys = [...(await redis.keys(`quota:*${run}*`))];
  if (keys.length) await redis.del(...keys);
  redis.disconnect();
});

test.skipIf(!up)("concurrent sends of one sample take one check", async () => {
  const who = user("a");
  const all = await Promise.all(Array.from({ length: 20 }, () => reserve(redis, who, `sample:${run}:1`)));
  expect(all.every((b) => b.ok)).toBe(true);
  expect(await used(who)).toBe(1);
});

test.skipIf(!up)("with the day's checks used up, no concurrent call is told yes, and nothing is recorded", async () => {
  const who = user("b");
  await reserve(redis, who); await reserve(redis, who);
  const all = await Promise.all(Array.from({ length: 20 }, (_, i) => reserve(redis, who, `sample:${run}:x${i % 3}`)));
  expect(all.some((b) => b.ok)).toBe(false);
  expect(await used(who)).toBe(2);
  expect(await redis.exists(`quota:once:sample:${run}:x0`)).toBe(0);
});

test.skipIf(!up)("one check left, many samples at once: exactly one gets it", async () => {
  const who = user("c");
  await reserve(redis, who);
  const all = await Promise.all(Array.from({ length: 10 }, (_, i) => reserve(redis, who, `sample:${run}:c${i}`)));
  expect(all.filter((b) => b.ok)).toHaveLength(1);
  expect(await used(who)).toBe(2);
});

test.skipIf(!up)("a retry after a failed enqueue takes nothing more; /check shares the same days", async () => {
  const who = user("d");
  expect((await reserve(redis, who, `sample:${run}:d`)).ok).toBe(true);
  expect((await reserve(redis, who, `sample:${run}:d`)).ok).toBe(true);
  expect(await used(who)).toBe(1);
  expect((await reserve(redis, who)).ok).toBe(true);
  expect((await reserve(redis, who)).ok).toBe(false);
});

test("exempt users have no limit and touch nothing", async () => {
  for (let i = 0; i < 5; i++) expect((await reserve(redis, "boss", `sample:${run}:${i}`)).ok).toBe(true);
});
