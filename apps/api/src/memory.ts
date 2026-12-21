// The writing memory: samples (what was sent) and their issues; patterns are the same mistake across samples.
import type { OpenAPIHono, z } from "@hono/zod-openapi";
import { baseLanguage, core, issueRecords, sentenceAt, words } from "@inmargin/checker";
import { routes, type CreateSample, type SampleIssue } from "@inmargin/contract";
import { feedback, sampleIssues, samples, type Db } from "@inmargin/db";
import { Queue } from "bullmq";
import type IORedis from "ioredis";
import { and, desc, eq, gte, ilike, inArray, lt, or, sql } from "drizzle-orm";
import type { Env } from "./auth";
import { reserve } from "./quota";

type Row = typeof samples.$inferSelect;
type IssueRow = typeof sampleIssues.$inferSelect;
type SampleIssueT = z.infer<typeof SampleIssue>;

const iso = (d: Date) => d.toISOString();

const issueView = (i: IssueRow): SampleIssueT => ({
  start: i.start, end: i.end, original: i.original, fix: i.fix, category: i.category as SampleIssueT["category"],
  severity: i.severity, hint: i.hint, explanation: i.explanation, action: i.action,
});

const sampleView = (s: Row, issues: IssueRow[]) => ({
  id: s.id, text: s.text, original: s.original, app: s.app, language: s.language, source: s.source,
  captured_at: iso(s.capturedAt), created_at: iso(s.createdAt), checked: s.checkedAt !== null,
  issues: issues.filter((i) => i.sampleId === s.id).sort((a, b) => a.start - b.start).map(issueView),
});

/** An issue's sample: the same id in the same workspace (the database's key says so too; the join says it again). */
const sameSample = and(eq(samples.id, sampleIssues.sampleId), eq(samples.workspaceId, sampleIssues.workspaceId));

const range = (col: typeof samples.capturedAt | typeof sampleIssues.capturedAt, from?: string, to?: string) =>
  [from ? gte(col, new Date(from)) : undefined, to ? lt(col, new Date(to)) : undefined];

/** Queues the server's check of a sample sent without issues, once its writer's daily budget covers it. Both the
 * reservation and the job are per version of the row (`revision`): a retried send takes nothing more and queues
 * nothing new, while a sample deleted and sent again with the same id is checked as the new row it is. Without
 * budget nothing is queued and the sample stays unchecked: nothing rechecks it by itself (the desktop got a 200 and
 * doesn't send it again), but the same id sent again later (a retry: after a failed enqueue, or explicit) reserves and
 * queues then, as the contract says (`checked`). */
async function schedule(queue: Queue, redis: IORedis, s: Row) {
  const version = `${s.id}.${s.revision}`;
  if (!(await reserve(redis, s.owner, `sample:${version}`)).ok) return;
  await queue.add("check", { sample: s.id, workspace: s.workspaceId, revision: s.revision, budget: true },
    { jobId: `check.${version}`, attempts: 3, backoff: { type: "exponential", delay: 30_000 }, removeOnComplete: 1000, removeOnFail: 5000 });
}

export function mountMemory(app: OpenAPIHono<Env>, db: Db, queue: Queue, redis: IORedis) {
  /** Issues of these samples, within the workspace (the samples were already read within it). */
  const issuesOf = (ws: string, ids: string[]) =>
    ids.length ? db.select().from(sampleIssues).where(and(eq(sampleIssues.workspaceId, ws), inArray(sampleIssues.sampleId, ids))) : Promise.resolve([]);

  app.openapi(routes.createFeedback, async (c) => {
    const b = c.req.valid("json");
    const a = c.get("actor");
    const [row] = await db.insert(feedback).values({
      workspaceId: a.workspace, owner: a.subject, client: a.client, kind: b.kind, text: b.text, issue: b.issue, note: b.note ?? null,
      language: b.language?.toLowerCase().split(/[-_]/)[0] ?? null, app: b.app ?? null, model: b.model ?? null,
    }).returning();
    return c.json({ id: row!.id, created_at: row!.createdAt.toISOString() }, 200);
  });

  // Idempotent by id within a workspace, concurrent retries included: only the request whose insert made the row
  // writes its issues. An id taken in another workspace writes nothing and answers 409. A failure after the commit
  // (queueing) is answered 500, and the client's retry queues it then.
  app.openapi(routes.createSample, async (c) => {
    const b = c.req.valid("json") as z.infer<typeof CreateSample>;
    const a = c.get("actor");
    const capturedAt = new Date(b.captured_at);
    const language = baseLanguage(b.language);
    await db.transaction(async (tx) => {
      const made = await tx.insert(samples).values({
        id: b.id, workspaceId: a.workspace, owner: a.subject, client: a.client, text: b.text, original: b.original ?? null,
        app: b.app ?? null, language, source: b.source, words: words(b.text), capturedAt, checkedAt: b.issues !== null ? new Date() : null,
      }).onConflictDoNothing().returning({ id: samples.id });
      if (!made.length) return;
      const rows = issueRecords({ workspaceId: a.workspace, id: b.id, text: b.text, capturedAt, language }, b.issues ?? []);
      if (rows.length) await tx.insert(sampleIssues).values(rows);
    });
    const [row] = await db.select().from(samples).where(and(eq(samples.id, b.id), eq(samples.workspaceId, a.workspace)));
    if (!row) return c.json({ error: "conflict", message: "this id is taken" }, 409 as never);
    if (!row.checkedAt) await schedule(queue, redis, row);
    return c.json(sampleView(row, await issuesOf(a.workspace, [row.id])), 200);
  });

  // Cursor: "<captured_at ISO>|<id>" of the last item, matching the (workspace, captured_at desc, id desc) index.
  app.openapi(routes.listSamples, async (c) => {
    const { limit, cursor, q, from, to, language } = c.req.valid("query");
    const ws = c.get("actor").workspace;
    const [at, id] = cursor ? cursor.split("|") : [];
    const rows = await db.select().from(samples).where(and(
      eq(samples.workspaceId, ws), ...range(samples.capturedAt, from, to), language ? eq(samples.language, language) : undefined,
      q ? ilike(samples.text, `%${q.replace(/[%_\\]/g, "\\$&")}%`) : undefined,
      at && id ? or(lt(samples.capturedAt, new Date(at)), and(eq(samples.capturedAt, new Date(at)), lt(samples.id, id))) : undefined,
    )).orderBy(desc(samples.capturedAt), desc(samples.id)).limit(limit + 1);
    const page = rows.slice(0, limit);
    const issues = await issuesOf(ws, page.map((s) => s.id));
    const last = page.at(-1);
    return c.json({ items: page.map((s) => sampleView(s, issues)), next: rows.length > limit && last ? `${iso(last.capturedAt)}|${last.id}` : null }, 200);
  });

  app.openapi(routes.getSample, async (c) => {
    const { id } = c.req.valid("param");
    const [row] = await db.select().from(samples).where(and(eq(samples.id, id), eq(samples.workspaceId, c.get("actor").workspace)));
    if (!row) return c.json({ error: "not_found", message: "no such sample" }, 404);
    return c.json(sampleView(row, await issuesOf(row.workspaceId, [id])), 200);
  });

  app.openapi(routes.deleteSample, async (c) => {
    const { id } = c.req.valid("param");
    const gone = await db.delete(samples).where(and(eq(samples.id, id), eq(samples.workspaceId, c.get("actor").workspace))).returning({ id: samples.id });
    return gone.length ? c.body(null, 204) : c.json({ error: "not_found", message: "no such sample" }, 404);
  });

  app.openapi(routes.listIssues, async (c) => {
    const { limit, cursor, category, pattern, from, to, language } = c.req.valid("query");
    const ws = c.get("actor").workspace;
    const [at, id] = cursor ? cursor.split("|") : [];
    const rows = await db.select({ i: sampleIssues, s: { text: samples.text, app: samples.app } }).from(sampleIssues)
      .innerJoin(samples, sameSample)
      .where(and(
        eq(sampleIssues.workspaceId, ws), ...range(sampleIssues.capturedAt, from, to),
        category ? eq(sampleIssues.category, category) : undefined,
        pattern ? eq(sampleIssues.patternKey, pattern) : undefined,
        language ? eq(sampleIssues.language, language) : undefined,
        at && id ? or(lt(sampleIssues.capturedAt, new Date(at)), and(eq(sampleIssues.capturedAt, new Date(at)), lt(sampleIssues.id, id))) : undefined,
      )).orderBy(desc(sampleIssues.capturedAt), desc(sampleIssues.id)).limit(limit + 1);
    const page = rows.slice(0, limit);
    const last = page.at(-1);
    return c.json({
      items: page.map(({ i, s }) => ({ ...issueView(i), id: i.id, sample_id: i.sampleId, app: s.app, language: i.language, captured_at: iso(i.capturedAt), sentence: sentenceAt(s.text, i.start, i.end) })),
      next: rows.length > limit && last ? `${iso(last.i.capturedAt)}|${last.i.id}` : null,
    }, 200);
  });

  app.openapi(routes.listPatterns, async (c) => {
    const { limit, category, min_count, min_days, severity, from, to, language } = c.req.valid("query");
    const ws = c.get("actor").workspace;
    const where = and(eq(sampleIssues.workspaceId, ws), ...range(sampleIssues.capturedAt, from, to), category ? eq(sampleIssues.category, category) : undefined,
      language ? eq(sampleIssues.language, language) : undefined, severity ? eq(sampleIssues.severity, severity) : undefined);
    const groups = await db.select({
      key: sampleIssues.patternKey,
      category: sql<string>`mode() within group (order by ${sampleIssues.category})`,
      language: sql<string | null>`mode() within group (order by ${sampleIssues.language})`,
      count: sql<number>`count(*)::int`,
      revealed: sql<number>`count(*) filter (where ${sampleIssues.action} in ('revealed', 'accepted'))::int`,
      lastSeen: sql<Date>`max(${sampleIssues.capturedAt})`,
    }).from(sampleIssues).where(where).groupBy(sampleIssues.patternKey)
      .having(and(sql`count(*) >= ${min_count}`, sql`count(distinct (${sampleIssues.capturedAt} at time zone 'UTC')::date) >= ${min_days}`)).orderBy(sql`count(*) desc`, sql`max(${sampleIssues.capturedAt}) desc`).limit(limit);
    const keys = groups.map((g) => g.key);
    const recent = keys.length ? await db.select({ i: sampleIssues, text: samples.text }).from(sampleIssues)
      .innerJoin(samples, sameSample)
      .where(and(where, inArray(sampleIssues.patternKey, keys))).orderBy(desc(sampleIssues.capturedAt)) : [];
    return c.json({
      items: groups.map((g) => {
        const mine = recent.filter((r) => r.i.patternKey === g.key);
        const first = mine[0]!.i;
        return {
          key: g.key, language: g.language, category: g.category as SampleIssueT["category"], ...core({ original: first.original, fix: first.fix, category: g.category }), count: g.count, revealed: g.revealed,
          last_seen: iso(new Date(g.lastSeen)), examples: [...new Set(mine.map((r) => sentenceAt(r.text, r.i.start, r.i.end)))].slice(0, 3),
        };
      }),
    }, 200);
  });

  app.openapi(routes.getStats, async (c) => {
    const { from, to, language } = c.req.valid("query");
    const ws = c.get("actor").workspace;
    const sWhere = and(eq(samples.workspaceId, ws), ...range(samples.capturedAt, from, to), language ? eq(samples.language, language) : undefined);
    const iWhere = and(eq(sampleIssues.workspaceId, ws), ...range(sampleIssues.capturedAt, from, to), language ? eq(sampleIssues.language, language) : undefined);
    const [t] = await db.select({ samples: sql<number>`count(*)::int`, words: sql<number>`coalesce(sum(${samples.words}), 0)::int` })
      .from(samples).where(sWhere);
    const cats = await db.select({ category: sampleIssues.category, count: sql<number>`count(*)::int` }).from(sampleIssues)
      .where(iWhere).groupBy(sampleIssues.category).orderBy(sql`count(*) desc`);
    const langSamples = await db.select({ language: samples.language, samples: sql<number>`count(*)::int`, words: sql<number>`coalesce(sum(${samples.words}), 0)::int` })
      .from(samples).where(sWhere).groupBy(samples.language).orderBy(sql`count(*) desc`);
    const langIssues = await db.select({ language: sampleIssues.language, issues: sql<number>`count(*)::int` }).from(sampleIssues).where(iWhere).groupBy(sampleIssues.language);
    const langs = langSamples.map((l) => ({ ...l, issues: langIssues.find((x) => x.language === l.language)?.issues ?? 0 }));
    const issues = cats.reduce((n, x) => n + x.count, 0);
    return c.json({
      samples: t!.samples, words: t!.words, issues,
      issues_per_100_words: t!.words ? Math.round((issues / t!.words) * 1000) / 10 : 0,
      by_category: cats.map((x) => ({ category: x.category as SampleIssueT["category"], count: x.count })),
      by_language: langs,
    }, 200);
  });
}
