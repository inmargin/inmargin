// The background check of one version of one sample. The model call sits between reading the sample and writing its
// issues; the sample may be deleted, or deleted and sent again with the same id, meanwhile. So the job names the
// version (workspace, id, revision), and both the read and the write are conditioned on it: an answer for an old
// version writes nothing.
import * as checker from "@inmargin/checker";
import { dictionaryOf, sampleIssues, samples, type Db } from "@inmargin/db";
import { and, eq, isNull } from "drizzle-orm";

export type Job = { sample: string; workspace?: string; revision?: string; budget?: boolean };
type Check = (i: checker.CheckInput) => Promise<checker.CheckOutput>;

export async function checkSample(db: Db, job: Job, check: Check, native?: string) {
  // Only the api queues checks, after reserving the writer's budget for this version; a job without that, or from
  // before jobs named a version, spends nothing.
  if (!job.budget || !job.workspace || !job.revision) return { skipped: "not a reserved check of a known version" };
  const version = and(eq(samples.id, job.sample), eq(samples.workspaceId, job.workspace), eq(samples.revision, job.revision));
  const [s] = await db.select().from(samples).where(version);
  if (!s) return { skipped: "gone" };
  if (s.checkedAt) return { skipped: "checked" };
  if (!checker.enabled) return { skipped: "no model" };   // kept unchecked; a later run with a model can pick it up
  const r = await check({ text: s.text, app: s.app, language: s.language ?? undefined, native_language: native, dictionary: await dictionaryOf(db, s.workspaceId) });
  const rows = checker.issueRecords({ workspaceId: s.workspaceId, id: s.id, text: s.text, capturedAt: s.capturedAt, language: r.language }, r.issues);
  const wrote = await db.transaction(async (tx) => {
    // Marks this version checked, if it is still there and unchecked; the row stays locked until the commit.
    const marked = await tx.update(samples).set({ checkedAt: new Date(), language: s.language ?? r.language })
      .where(and(version, isNull(samples.checkedAt))).returning({ id: samples.id });
    if (!marked.length) return false;
    await tx.delete(sampleIssues).where(and(eq(sampleIssues.workspaceId, s.workspaceId), eq(sampleIssues.sampleId, s.id)));
    if (rows.length) await tx.insert(sampleIssues).values(rows);
    return true;
  });
  return wrote ? { issues: rows.length, model: r.model } : { skipped: "changed while checking" };
}
