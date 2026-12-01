// Background work, off the request path. A sample sent without issues (the writer sent it before a check came back,
// or a client that doesn't check) is checked here, and its issues join the memory.
import * as checker from "@inmargin/checker";
import { sampleIssues, samples, connect } from "@inmargin/db";
import { Worker } from "bullmq";
import { eq } from "drizzle-orm";
import IORedis from "ioredis";

const env = (k: string, d?: string) => process.env[k] ?? d ?? (() => { throw new Error(`${k} is not set`); })();
const db = connect(env("DATABASE_URL"));
const connection = new IORedis(env("REDIS_URL", "redis://localhost:41721"), { maxRetriesPerRequest: null });
const NATIVE = process.env.DEFAULT_NATIVE_LANGUAGE;

new Worker<{ sample: string }>("samples", async (job) => {
  const [s] = await db.select().from(samples).where(eq(samples.id, job.data.sample));
  if (!s || s.checkedAt) return;
  if (!checker.enabled) return;   // kept unchecked; a later run with a model configured can pick it up
  const r = await checker.check({ text: s.text, app: s.app, language: s.language ?? undefined, native_language: NATIVE });
  await db.transaction(async (tx) => {
    await tx.delete(sampleIssues).where(eq(sampleIssues.sampleId, s.id));
    if (r.issues.length) {
      await tx.insert(sampleIssues).values(r.issues.map((i) => ({
        workspaceId: s.workspaceId, sampleId: s.id, start: i.start, end: i.end, original: i.original, fix: i.fix, category: i.category,
        severity: i.severity, hint: i.hint, explanation: i.explanation, action: "none" as const, patternKey: checker.patternKey(i), capturedAt: s.capturedAt,
        language: r.language,
      })));
    }
    await tx.update(samples).set({ checkedAt: new Date(), language: s.language ?? r.language }).where(eq(samples.id, s.id));
  });
  return { issues: r.issues.length, model: r.model };
}, { connection, concurrency: 4 });

console.log(`worker: checking samples (model ${checker.FAKE_LABEL}${checker.enabled ? "" : ", disabled"})`);
