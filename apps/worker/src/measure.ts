// How many people sign up, keep their first text, fix their first mistake, and come back: facts for a measurement
// service of the server's own, so whoever runs InMargin knows what works. Off unless MEASUREMENT_URL and MEASUREMENT_KEY
// are set: a self-hosted server sends nothing. What leaves is a code in place of the person, what happened and when,
// where they came from and whether they signed up on a Mac, on Windows or on the web;
// never a name, an email, an app or a word of what was written.
// Read from the tables on every sweep: nothing a person does waits on it, and a fact sent twice counts once (messageId).
// The service speaks the usual track/identify batch (Segment's).
import { sampleIssues, samples, type Db } from "@inmargin/db";
import { and, eq, sql } from "drizzle-orm";
import { createHash } from "node:crypto";

type Message = { type: "track" | "identify"; messageId: string; event?: string; userId: string; timestamp: string; context?: Record<string, unknown> };
export type Signup = { id: string; at: string; source: Record<string, string> | null; platform?: "mac" | "windows" | "web" | null };
/** A person's first text kept, or first mistake fixed. `at`: when it was written; `seen`: when the server had it. */
export type First = { event: "first_text" | "first_fix"; id: string; at: Date | string; seen: Date | string };

const code = (id: string) => createHash("sha256").update(`inmargin:${id}`).digest("hex").slice(0, 32);

export function messages(signups: Signup[], firsts: Pick<First, "event" | "id" | "at">[], days: { id: string; day: string; at: Date | string }[]): Message[] {
  const out: Message[] = [];
  const track = (event: string, id: string, at: Date | string, key = "", context?: Message["context"]) =>
    out.push({ type: "track", messageId: `${event}:${code(id)}${key}`, event, userId: code(id), timestamp: new Date(at).toISOString(), ...(context && { context }) });
  for (const s of signups) {
    if (s.source) {
      const touch = { ...s.source, at: s.at };
      out.push({ type: "identify", messageId: `identify:${code(s.id)}`, userId: code(s.id), timestamp: s.at, context: { touch: { first: touch, last: touch } } });
    }
    track("signup", s.id, s.at, "", s.platform ? { platform: s.platform } : undefined);
  }
  for (const f of firsts) track(f.event, f.id, f.at);
  for (const d of days) track("active_day", d.id, d.at, `:${d.day}`);
  return out;
}

const at = (d: Date) => sql`${d.toISOString()}::timestamptz`;
const written = sql<string>`min(${samples.capturedAt})`, arrived = sql<string>`min(${samples.createdAt})`;

/** Each person's first text and first fix, of those that came in since then. */
export async function firsts(db: Db, since: Date): Promise<First[]> {
  const text = await db.select({ id: samples.owner, at: written, seen: arrived }).from(samples).groupBy(samples.owner).having(sql`min(${samples.createdAt}) >= ${at(since)}`);
  const fix = await db.select({ id: samples.owner, at: written, seen: arrived }).from(samples)
    .innerJoin(sampleIssues, and(eq(sampleIssues.workspaceId, samples.workspaceId), eq(sampleIssues.sampleId, samples.id))).where(eq(sampleIssues.action, "accepted"))
    .groupBy(samples.owner).having(sql`min(${samples.createdAt}) >= ${at(since)}`);
  return [...text.map((f) => ({ event: "first_text" as const, ...f })), ...fix.map((f) => ({ event: "first_fix" as const, ...f }))];
}

async function facts(db: Db, since: Date, signups: Signup[]) {
  const day = sql<string>`(${samples.capturedAt} at time zone 'UTC')::date::text`;
  const days = await db.select({ id: samples.owner, day, at: written }).from(samples).where(sql`${samples.createdAt} >= ${at(since)}`).groupBy(samples.owner, day);
  return messages(signups, await firsts(db, since), days);
}

/** The identity provider's internal port: who signed up, as ids. */
export type Auth = { authUrl: string; authSecret: string };
type Config = Auth & { url: string; key: string };

export async function signups(c: Auth, since: Date): Promise<Signup[]> {
  const res = await fetch(`${c.authUrl}/internal/signups?since=${encodeURIComponent(since.toISOString())}`, { headers: { authorization: `Bearer ${c.authSecret}` }, signal: AbortSignal.timeout(10_000) });
  if (!res.ok) throw new Error(`sign-ups: ${res.status}`);
  return ((await res.json()) as { items: Signup[] }).items;
}
export const auth = ({ AUTH_INTERNAL_URL: authUrl = "http://localhost:41716", INTERNAL_SECRET: authSecret }: Record<string, string | undefined>): Auth | null =>
  (authSecret ? { authUrl, authSecret } : null);

/** Sends what happened in the last `days`. Throws when something doesn't answer: the next sweep covers it. */
export async function sweep(db: Db, c: Config, days = 7) {
  const since = new Date(Date.now() - days * 86400_000);
  const batch = await facts(db, since, await signups(c, since));
  for (let i = 0; i < batch.length; i += 500) {
    const res = await fetch(`${c.url.replace(/\/$/, "")}/v1/batch`, {
      method: "POST", headers: { "content-type": "application/json", authorization: `Bearer ${c.key}` },
      body: JSON.stringify({ batch: batch.slice(i, i + 500) }), signal: AbortSignal.timeout(10_000),
    });
    if (!res.ok) throw new Error(`measurement: ${res.status}`);
  }
  return batch.length;
}

export function config(env: Record<string, string | undefined>): Config | null {
  const { MEASUREMENT_URL: url, MEASUREMENT_KEY: key } = env, a = auth(env);
  return url && key && a ? { url, key, ...a } : null;
}
