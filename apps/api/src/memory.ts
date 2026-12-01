// The writing memory: samples (what was sent) and their issues; patterns are the same mistake across samples.
import type { OpenAPIHono, z } from "@hono/zod-openapi";
import { core, patternKey, sentenceAt, words } from "@inmargin/checker";
import { routes, type CreateSample, type SampleIssue } from "@inmargin/contract";
import { feedback, sampleIssues, samples, type Db } from "@inmargin/db";
import { Queue } from "bullmq";
import { and, desc, eq, gte, ilike, inArray, lt, or, sql } from "drizzle-orm";
import type { Env } from "./auth";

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

/** Keeps only issues whose offsets point at what they say is there (a client's bug must not poison the memory): the
 * original, or for an accepted one its fix, which is in the text now. */
export function issueRows(ws: string, sampleId: string, text: string, capturedAt: Date, issues: SampleIssueT[], language: string | null) {
  return issues
    .filter((i) => i.end > i.start && text.slice(i.start, i.end) === (i.action === "accepted" ? i.fix : i.original))
    .map((i) => ({
      workspaceId: ws, sampleId, start: i.start, end: i.end, original: i.original, fix: i.fix, category: i.category,
      severity: i.severity, hint: i.hint, explanation: i.explanation, action: i.action ?? "none", patternKey: patternKey(i), capturedAt, language,
    }));
}

const range = (col: typeof samples.capturedAt | typeof sampleIssues.capturedAt, from?: string, to?: string) =>
  [from ? gte(col, new Date(from)) : undefined, to ? lt(col, new Date(to)) : undefined];

export function mountMemory(app: OpenAPIHono<Env>, db: Db, queue: Queue) {
  app.openapi(routes.createFeedback, async (c) => {
    const b = c.req.valid("json");
    const a = c.get("actor");
    const [row] = await db.insert(feedback).values({
      workspaceId: a.workspace, owner: a.subject, client: a.client, kind: b.kind, text: b.text, issue: b.issue, note: b.note ?? null,
      language: b.language?.toLowerCase().split(/[-_]/)[0] ?? null, app: b.app ?? null, model: b.model ?? null,
    }).returning();
    return c.json({ id: row!.id, created_at: row!.createdAt.toISOString() }, 200);
  });

  app.openapi(routes.createSample, async (c) => {
    const b = c.req.valid("json") as z.infer<typeof CreateSample>;
    const a = c.get("actor");
    const capturedAt = new Date(b.captured_at);
    const [existing] = await db.select().from(samples).where(and(eq(samples.id, b.id), eq(samples.workspaceId, a.workspace)));
    if (!existing) {
      const checked = b.issues !== null;
      await db.transaction(async (tx) => {
        await tx.insert(samples).values({
          id: b.id, workspaceId: a.workspace, owner: a.subject, client: a.client, text: b.text, original: b.original ?? null,
          app: b.app ?? null, language: b.language?.toLowerCase().split(/[-_]/)[0] ?? null, source: b.source, words: words(b.text), capturedAt,
          checkedAt: checked ? new Date() : null,
        }).onConflictDoNothing();
        const rows = issueRows(a.workspace, b.id, b.text, capturedAt, b.issues ?? [], b.language?.toLowerCase().split(/[-_]/)[0] ?? null);
        if (rows.length) await tx.insert(sampleIssues).values(rows);
      });
      if (!checked) await queue.add("check", { sample: b.id }, { jobId: `check.${b.id}`, attempts: 3, backoff: { type: "exponential", delay: 30_000 }, removeOnComplete: 1000, removeOnFail: 5000 });
    }
    const [row] = await db.select().from(samples).where(eq(samples.id, b.id));
    if (!row || row.workspaceId !== a.workspace) return c.json({ error: "conflict", message: "this id is taken" }, 409 as never);
    return c.json(sampleView(row, await db.select().from(sampleIssues).where(eq(sampleIssues.sampleId, b.id))), 200);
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
    const issues = page.length ? await db.select().from(sampleIssues).where(inArray(sampleIssues.sampleId, page.map((s) => s.id))) : [];
    const last = page.at(-1);
    return c.json({ items: page.map((s) => sampleView(s, issues)), next: rows.length > limit && last ? `${iso(last.capturedAt)}|${last.id}` : null }, 200);
  });

  app.openapi(routes.getSample, async (c) => {
    const { id } = c.req.valid("param");
    const [row] = await db.select().from(samples).where(and(eq(samples.id, id), eq(samples.workspaceId, c.get("actor").workspace)));
    if (!row) return c.json({ error: "not_found", message: "no such sample" }, 404);
    return c.json(sampleView(row, await db.select().from(sampleIssues).where(eq(sampleIssues.sampleId, id))), 200);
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
      .innerJoin(samples, eq(samples.id, sampleIssues.sampleId))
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
    const { limit, category, min_count, from, to, language } = c.req.valid("query");
    const ws = c.get("actor").workspace;
    const where = and(eq(sampleIssues.workspaceId, ws), ...range(sampleIssues.capturedAt, from, to), category ? eq(sampleIssues.category, category) : undefined,
      language ? eq(sampleIssues.language, language) : undefined);
    const groups = await db.select({
      key: sampleIssues.patternKey,
      category: sql<string>`mode() within group (order by ${sampleIssues.category})`,
      language: sql<string | null>`mode() within group (order by ${sampleIssues.language})`,
      count: sql<number>`count(*)::int`,
      revealed: sql<number>`count(*) filter (where ${sampleIssues.action} in ('revealed', 'accepted'))::int`,
      lastSeen: sql<Date>`max(${sampleIssues.capturedAt})`,
    }).from(sampleIssues).where(where).groupBy(sampleIssues.patternKey)
      .having(sql`count(*) >= ${min_count}`).orderBy(sql`count(*) desc`, sql`max(${sampleIssues.capturedAt}) desc`).limit(limit);
    const keys = groups.map((g) => g.key);
    const recent = keys.length ? await db.select({ i: sampleIssues, text: samples.text }).from(sampleIssues)
      .innerJoin(samples, eq(samples.id, sampleIssues.sampleId))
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
