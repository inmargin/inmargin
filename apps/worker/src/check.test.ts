// Against the dev database (DATABASE_URL), with a checker the test holds back: the sample changes while the "model"
// is thinking. Synthetic rows, removed after.
import { afterAll, expect, test } from "bun:test";
import { connect, dictionaryTerms, sampleIssues, samples } from "@inmargin/db";
import type * as checker from "@inmargin/checker";
import { eq } from "drizzle-orm";

process.env.LLM_PROVIDER = "fake";
const { checkSample } = await import("./check");
const URL = process.env.DATABASE_URL;
const db = URL ? connect(URL) : (null as never);
const WS = `test-${crypto.randomUUID()}`;
const text = "It depends of the budget, I'm agree with it.";

/** A checker that answers only when told to. */
function held() {
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  let started!: () => void;
  const asked = new Promise<void>((r) => (started = r));
  const check = async (i: checker.CheckInput): Promise<checker.CheckOutput> => {
    started();
    await gate;
    return { language: "en", issues: [{ start: 3, end: 15, original: "depends of t", fix: "depends on t", category: "preposition", severity: "error", hint: "h", explanation: "e" }], rewrite: null, tone: null, model: "held", took_ms: 0 };
  };
  return { check, release, asked };
}

const insert = async (id: string) => (await db.insert(samples).values({
  id, workspaceId: WS, owner: "t", text, source: "typing", words: 9, capturedAt: new Date(), checkedAt: null,
}).returning())[0]!;

afterAll(async () => {
  if (!URL) return;
  await db.delete(samples).where(eq(samples.workspaceId, WS));
  await db.delete(dictionaryTerms).where(eq(dictionaryTerms.workspaceId, WS));
});

test.skipIf(!URL)("the checker gets the sample's own workspace's dictionary", async () => {
  const s = await insert(crypto.randomUUID());
  await db.insert(dictionaryTerms).values([{ workspaceId: WS, owner: "t", term: "Hompp", key: "hompp" }, { workspaceId: `${WS}-other`, owner: "t", term: "Other", key: "other" }]);
  let got: string[] | undefined;
  await checkSample(db, { sample: s.id, workspace: WS, revision: s.revision, budget: true }, async (i) => {
    got = i.dictionary;
    return { language: "en", issues: [], rewrite: null, tone: null, model: "m", took_ms: 0 };
  });
  await db.delete(dictionaryTerms).where(eq(dictionaryTerms.workspaceId, `${WS}-other`));
  expect(got).toEqual(["Hompp"]);
});

test.skipIf(!URL)("an answer for a sample deleted and sent again meanwhile writes nothing to the new one", async () => {
  const id = crypto.randomUUID();
  const old = await insert(id);
  const h = held();
  const job = checkSample(db, { sample: id, workspace: WS, revision: old.revision, budget: true }, h.check);
  await h.asked;
  await db.delete(samples).where(eq(samples.id, id));
  const fresh = await insert(id);
  expect(fresh.revision).not.toBe(old.revision);
  h.release();
  expect(await job).toMatchObject({ skipped: "changed while checking" });
  const [now] = await db.select().from(samples).where(eq(samples.id, id));
  expect(now!.checkedAt).toBeNull();
  expect(await db.select().from(sampleIssues).where(eq(sampleIssues.sampleId, id))).toHaveLength(0);
});

test.skipIf(!URL)("a job for an old version doesn't call the model at all", async () => {
  const id = crypto.randomUUID();
  await insert(id);
  let called = 0;
  const r = await checkSample(db, { sample: id, workspace: WS, revision: crypto.randomUUID(), budget: true }, async () => { called++; throw new Error("no"); });
  expect(r).toMatchObject({ skipped: "gone" });
  expect(called).toBe(0);
});

test.skipIf(!URL)("nor does one for another workspace, or one without a reserved budget", async () => {
  const id = crypto.randomUUID();
  const s = await insert(id);
  const never = async () => { throw new Error("the model was called"); };
  expect(await checkSample(db, { sample: id, workspace: "someone-else", revision: s.revision, budget: true }, never)).toMatchObject({ skipped: "gone" });
  expect(await checkSample(db, { sample: id, workspace: WS, revision: s.revision }, never)).toMatchObject({ skipped: expect.any(String) });
});

test.skipIf(!URL)("the current version is checked", async () => {
  const id = crypto.randomUUID();
  const s = await insert(id);
  const h = held();
  const job = checkSample(db, { sample: id, workspace: WS, revision: s.revision, budget: true }, h.check);
  h.release();
  expect(await job).toMatchObject({ issues: 1 });
  const [now] = await db.select().from(samples).where(eq(samples.id, id));
  expect(now!.checkedAt).not.toBeNull();
});
