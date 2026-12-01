// Recomputes every issue's pattern_key with the checker's current patternKey (run once after it changes). Idempotent.
//   DATABASE_URL=… bun apps/worker/src/repattern.ts      (in the cluster: kubectl exec deploy/inmargin-worker -- …)
import { patternKey } from "@inmargin/checker";
import { connect, sampleIssues } from "@inmargin/db";
import { eq } from "drizzle-orm";

const db = connect(process.env.DATABASE_URL ?? (() => { throw new Error("DATABASE_URL is not set"); })());
const rows = await db.select().from(sampleIssues);
let changed = 0;
for (const r of rows) {
  const key = patternKey(r);
  if (key !== r.patternKey) {
    await db.update(sampleIssues).set({ patternKey: key }).where(eq(sampleIssues.id, r.id));
    changed++;
  }
}
console.log(`${changed} of ${rows.length} issues re-keyed`);
process.exit(0);
