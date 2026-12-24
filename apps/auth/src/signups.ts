// Where each new account came from: the campaign labels (utm_*) its sign-up page was opened with, which the landing page
// and the portal hand over in the address; without them (someone who downloaded the app), what the person answered, if
// they did. And where it was made: the app on a Mac or on Windows, or the web. No cookie, nothing about the person. Read
// by the worker (measure.ts) when the server measures its own funnel; otherwise it is only kept.
import { pool } from "./auth";

export const LABELS = ["utm_source", "utm_medium", "utm_campaign", "utm_content"] as const;
export type Source = Partial<Record<(typeof LABELS)[number], string>>;

/** What "How did you hear about us?" can be answered with: a list, never free text. The names campaigns use too. */
export const HEARD = ["instagram", "facebook", "x", "google", "github", "friend", "other"] as const;
export type Platform = "mac" | "windows" | "web";

export async function ensureSignupSources() {
  await pool.query(`CREATE TABLE IF NOT EXISTS "signupSource" (
    "userId" text PRIMARY KEY REFERENCES "user"(id) ON DELETE CASCADE,
    source jsonb NOT NULL
  )`);
  await pool.query(`ALTER TABLE "signupSource" ADD COLUMN IF NOT EXISTS platform text`);
}

/** The labels of an address, short ones only. */
export function sourceOf(query: string): Source | null {
  const q = new URLSearchParams(query), s: Source = {};
  for (const k of LABELS) { const v = q.get(k)?.trim(); if (v) s[k] = v.slice(0, 100); }
  return Object.keys(s).length ? s : null;
}

/** The person's own answer, marked as such (`told`): it is not a link that was followed. */
export const heardFrom = (answer: unknown): Source | null =>
  (HEARD.includes(answer as (typeof HEARD)[number]) ? { utm_source: answer as string, utm_medium: "told" } : null);

/** The app's sign-in happens in the browser of the computer it runs on, which says what that is. */
export function platformOf(query: string, userAgent = ""): Platform | null {
  const client = new URLSearchParams(query).get("client_id");
  if (client !== "inmargin-desktop") return client ? "web" : null;
  return /Windows/.test(userAgent) ? "windows" : /Macintosh/.test(userAgent) ? "mac" : null;
}

export const keepSource = (userId: string, s: Source | null, platform: Platform | null) =>
  pool.query(`INSERT INTO "signupSource" ("userId", source, platform) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING`, [userId, JSON.stringify(s ?? {}), platform]);

/** Accounts made since then: their id, when, from where and on what. Never a name or an email. */
export async function signupsSince(since: Date) {
  const { rows } = await pool.query<{ id: string; at: Date; source: Source | null; platform: Platform | null }>(
    `SELECT u.id, u."createdAt" AS at, nullif(s.source, '{}'::jsonb) AS source, s.platform FROM "user" u LEFT JOIN "signupSource" s ON s."userId" = u.id WHERE u."createdAt" >= $1 ORDER BY u."createdAt"`, [since]);
  return rows;
}
