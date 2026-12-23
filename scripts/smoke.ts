// End-to-end check, as the Mac app does it, through the SDK: a new user signs up inside an OAuth flow (authorization
// code + PKCE, the first-party client "inmargin-desktop"), gets a token, checks a text, sends samples (with issues,
// and without, for the worker), and reads the memory back: samples, issues, patterns, stats. Then isolation.
//   bun scripts/smoke.ts            (auth, api and worker running; LLM_PROVIDER=fake gives fixed answers)
import { createClient, InmarginError } from "@inmargin/sdk";
import { connect, sampleIssues, samples as samplesT } from "@inmargin/db";
import { and, eq } from "drizzle-orm";

const AUTH = process.env.AUTH_URL ?? "http://localhost:41710";
const API = process.env.API_URL ?? "http://localhost:41711";
const REDIRECT = "http://127.0.0.1:41719/callback";
const CLIENT = "inmargin-desktop";
const SCOPE = "openid profile email offline_access check memory:read memory:write";

const step = (name: string, ok: boolean, detail?: unknown) => { console.log(`${ok ? "✓" : "✗"} ${name}`, detail ?? ""); if (!ok) process.exit(1); };
const b64url = (b: ArrayBuffer | Uint8Array) => Buffer.from(b as ArrayBuffer).toString("base64url");
const form = (o: Record<string, string>) => ({ method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: new URLSearchParams(o) });

/** A fresh user, signed up through the desktop app's own OAuth flow; returns an access token. */
async function signUp(email: string): Promise<string> {
  const jar = new Map<string, string>();
  const go = async (url: string, init: RequestInit = {}) => {
    const res = await fetch(url, { ...init, redirect: "manual", headers: { ...init.headers, cookie: [...jar].map(([k, v]) => `${k}=${v}`).join("; ") } });
    for (const c of res.headers.getSetCookie()) { const [kv] = c.split(";"); const i = kv!.indexOf("="); jar.set(kv!.slice(0, i), kv!.slice(i + 1)); }
    return res;
  };
  const verifier = b64url(crypto.getRandomValues(new Uint8Array(32)));
  const challenge = b64url(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  const q = new URLSearchParams({ response_type: "code", client_id: CLIENT, redirect_uri: REDIRECT, state: "s", scope: SCOPE,
    code_challenge: challenge, code_challenge_method: "S256", resource: API, utm_source: "smoke" });
  let loc = (await go(`${AUTH}/api/auth/oauth2/authorize?${q}`)).headers.get("location") ?? "";
  step("authorize → sign-in", loc.includes("/sign-in"), loc.slice(0, 60));
  let res = await go(new URL(loc, AUTH).href.replace("/sign-in", "/sign-up"), form({ email, password: "smoke-password-1", name: "Smoke" }));
  loc = res.headers.get("location") ?? "";
  while (loc && !loc.startsWith(REDIRECT) && !loc.includes("error=")) { res = await go(new URL(loc, AUTH).href); loc = res.headers.get("location") ?? ""; }
  const code = loc.startsWith(REDIRECT) ? new URL(loc).searchParams.get("code") : null;
  step("sign-up returns a code (first-party: no consent)", !!code, loc.slice(0, 100));
  const tok = await fetch(`${AUTH}/api/auth/oauth2/token`, form({ grant_type: "authorization_code", code: code!, redirect_uri: REDIRECT, client_id: CLIENT, code_verifier: verifier, resource: API }));
  const t = await tok.json() as { access_token: string; refresh_token?: string };
  step("token exchange", tok.ok && !!t.access_token, `refresh: ${!!t.refresh_token}`);
  return t.access_token;
}

// Where the worker's facts and key moments go in the test copy (compose.test.yaml): here.
const measured: { event?: string; type: string }[] = [], told: string[] = [];
const listening = process.env.TELEGRAM_API?.startsWith("http://localhost:")
  ? Bun.serve({ port: Number(new URL(process.env.TELEGRAM_API).port), async fetch(req) {
      const body = await req.json() as { batch?: typeof measured; text?: string };
      measured.push(...(body.batch ?? []));
      if (body.text) told.push(body.text);
      return Response.json({ ok: true });
    } })
  : null;

let quotaToken = "";
const token = await signUp(`smoke+${Date.now()}@inmargin.dev`);
const im = createClient({ baseUrl: API, token });

const me = await im.me();
step("me", !!me.workspace && me.scopes.includes("check"), { workspace: me.workspace, client: me.client });

// 1. checking: what the Mac app does after a pause in typing
const text = "Hi team, I'm agree with the plan but it will depend of the review. I will send the doc until Friday.";
const r = await im.check({ text, native_language: "pt-BR", app: "com.tinyspeck.slackmacgap" });
step("check finds issues", r.issues.length >= 2, r.issues.map((i) => `${i.original}→${i.fix} (${i.category})`));
step("offsets point at the quotes", r.issues.every((i) => text.slice(i.start, i.end) === i.original));
step("hints don't give the fix away", r.issues.every((i) => !i.hint.toLowerCase().includes(i.fix.toLowerCase())), r.issues.map((i) => i.hint));
const fb = await im.feedback.create({ text, issue: r.issues[0]!, kind: "wrong", model: r.model, app: "com.tinyspeck.slackmacgap" });
step("feedback on a suggestion is kept", !!fb.id, fb);
const rw = await im.rewrite({ text: "can you explain me the informations?", tone: "formal" });
step("rewrite", rw.text.length > 0, rw.text);

// 2. remembering: what the Mac app sends when a message goes out
const sent = { id: crypto.randomUUID(), text, app: "com.tinyspeck.slackmacgap", language: "en", source: "typing" as const, captured_at: new Date().toISOString(),
  issues: r.issues.map((i, n) => ({ ...i, action: n === 0 ? "revealed" as const : "none" as const })) };
const s1 = await im.samples.create(sent);
step("sample with issues", s1.checked && s1.issues.length === r.issues.length && s1.issues[0]!.action === "revealed");
const again = await im.samples.create(sent);
step("same id again is the same sample", again.id === s1.id && again.issues.length === s1.issues.length);
const bad = await im.samples.create({ ...sent, id: crypto.randomUUID(), issues: [{ ...r.issues[0]!, start: 0, end: 3, action: "none" }] });
step("issues whose offsets don't match are dropped", bad.issues.length === 0);
await im.samples.delete(bad.id);

const later = await im.samples.create({ id: crypto.randomUUID(), text: "It depends of the budget, I'm agree.", source: "typing", captured_at: new Date().toISOString(), issues: null });
step("sample without issues waits for the worker", !later.checked);
let checked = later;
for (let i = 0; i < 100 && !checked.checked; i++) { await Bun.sleep(250); checked = await im.samples.get(later.id); }
step("the worker checked it", checked.checked && checked.issues.length > 0, checked.issues.map((i) => i.original));

// 3. the memory
const samples = await im.samples.list({ limit: 10 });
step("samples, newest first", samples.items.length === 2 && samples.items[0]!.id === later.id);
const found = await im.samples.list({ q: "review" });
step("samples by words", found.items.length === 1 && found.items[0]!.id === s1.id);
const issues = await im.issues.list({ category: "grammar" });
step("issues by category, with their sentence", issues.items.length >= 1 && issues.items.every((i) => i.sentence.length > 0), issues.items.map((i) => i.sentence));
const patterns = await im.patterns.list({});
const agree = patterns.items.find((p) => p.original.toLowerCase().includes("agree"));
step("patterns group the same mistake", !!agree && agree.count === 2, patterns.items.map((p) => `${p.key} ×${p.count} (revealed ${p.revealed})`));
const strict = await im.patterns.list({ severity: "suggestion" });
step("patterns by severity", !strict.items.some((p) => p.key === agree?.key));
const errors = await im.patterns.list({ severity: "error" }), twoDays = await im.patterns.list({ min_days: 2 });
step("patterns by days seen (both today: one day)", errors.items.some((p) => p.key === agree?.key) && !twoDays.items.some((p) => p.key === agree?.key));
const occ = await im.issues.list({ pattern: agree!.key });
step("a pattern's occurrences", occ.items.length === 2);
const stats = await im.stats();
step("stats", stats.samples === 2 && stats.issues >= 3 && stats.words > 20, { samples: stats.samples, issues: stats.issues });

// 3b. any language: Portuguese is checked in Portuguese and kept apart
const pt = "Fazem dois anos que eu trabalho nesse projeto.";
const rp = await im.check({ text: pt, native_language: "pt-BR" });
step("Portuguese is checked too, as Portuguese", rp.language === "pt" && rp.issues.length >= 1, { language: rp.language, issues: rp.issues.map((i) => `${i.original}→${i.fix}`) });
await im.samples.create({ id: crypto.randomUUID(), text: pt, language: "pt-BR", source: "typing", captured_at: new Date().toISOString(),
  issues: rp.issues.map((i) => ({ ...i, action: "none" as const })) });
const ptOnly = await im.samples.list({ language: "pt" });
step("samples by language", ptOnly.items.length === 1 && ptOnly.items[0]!.language === "pt");
const byLang = await im.stats();
step("stats by language", byLang.by_language.some((l) => l.language === "pt" && l.samples === 1 && l.issues >= 1) && byLang.by_language.some((l) => l.language === "en"), byLang.by_language);
const enPatterns = await im.patterns.list({ language: "en" });
step("patterns by language", enPatterns.items.every((p) => p.language === "en") && enPatterns.items.length > 0);

// 3c. the dictionary: a term is left alone by the check, the rewrite and the worker, until it is removed. A person of its own:
// five checks, a day's worth where the api has the tests' limit
const dict = createClient({ baseUrl: API, token: await signUp(`smoke-dict+${Date.now()}@inmargin.dev`) });
const named = "The hompp will depend of the review.";
const flagged = async () => (await dict.check({ text: named, language: "en" })).issues.map((i) => i.original);
const before = await flagged();
const term = await dict.dictionary.add({ term: " Hompp " });
const twice = await dict.dictionary.add({ term: "hompp" });
step("a term is in the dictionary once", term.term === "Hompp" && twice.id === term.id && (await dict.dictionary.list()).items.length === 1);
if (before.includes("hompp")) step("a term isn't flagged, the words around it are", (await flagged()).join() === "depend of", before);
const formal = await dict.rewrite({ text: named, tone: "formal" });
step("a rewrite keeps it", /hompp/.test(formal.text), formal.text);
let background = await dict.samples.create({ id: crypto.randomUUID(), text: named, language: "en", source: "typing", captured_at: new Date().toISOString(), issues: null });
for (let i = 0; i < 100 && !background.checked; i++) { await Bun.sleep(250); background = await dict.samples.get(background.id); }
step("nor does the worker flag it", background.checked && !background.issues.some((i) => i.original === "hompp"), background.issues.map((i) => i.original));
await dict.samples.delete(background.id);
const blank = await dict.dictionary.add({ term: " … " }).catch((e: InmarginError) => e);
step("a term needs a letter or a digit", blank instanceof InmarginError && blank.status === 400);
const notTheirs = await im.dictionary.delete(term.id).catch((e: InmarginError) => e);
step("another user's dictionary is theirs", (await im.dictionary.list()).items.length === 0 && notTheirs instanceof InmarginError && notTheirs.status === 404);
await dict.dictionary.delete(term.id);
step("removed, it is checked again", (await dict.dictionary.list()).items.length === 0 && (await flagged()).join() === before.join());

// 4. isolation and auth
const other = createClient({ baseUrl: API, token: await signUp(`smoke2+${Date.now()}@inmargin.dev`) });
step("another user sees nothing", (await other.samples.list()).items.length === 0 && (await other.patterns.list()).items.length === 0);
const denied = await other.samples.get(s1.id).catch((e: InmarginError) => e);
step("nor another's sample", denied instanceof InmarginError && denied.status === 404);
const otherMe = await other.me();
const stolen = await other.samples.create({ ...sent }).catch((e: InmarginError) => e);
step("an id taken in another workspace is refused", stolen instanceof InmarginError && stolen.status === 409);
const db = connect(process.env.DATABASE_URL ?? (() => { throw new Error("DATABASE_URL is not set (the smoke reads the database too)"); })());
const leaked = await db.select().from(sampleIssues).where(eq(sampleIssues.workspaceId, otherMe.workspace));
step("…and writes nothing", leaked.length === 0, leaked.length);
const raw = await db.insert(sampleIssues).values({ workspaceId: otherMe.workspace, sampleId: s1.id, start: 0, end: 2, original: "Hi", fix: "Hello",
  category: "other", severity: "suggestion", hint: "h", explanation: "e", action: "none", patternKey: "smoke", capturedAt: new Date() }).then(() => null, (e: Error) => e);
step("the database refuses an issue pointing at another workspace's sample", raw !== null, (raw as { cause?: { message?: string } } | null)?.cause?.message ?? raw?.message);

// retries of one send, all at once: one sample, its issues once
const burst = { ...sent, id: crypto.randomUUID() };
const all = await Promise.all(Array.from({ length: 6 }, () => im.samples.create(burst)));
const kept = await db.select().from(sampleIssues).where(and(eq(sampleIssues.workspaceId, me.workspace), eq(sampleIssues.sampleId, burst.id)));
step("concurrent retries keep one copy of the issues", all.every((x) => x.id === burst.id && x.issues.length === r.issues.length) && kept.length === r.issues.length, kept.length);
await im.samples.delete(burst.id);
const cascade = await db.select().from(sampleIssues).where(eq(sampleIssues.sampleId, burst.id));
step("deleting a sample deletes its issues", cascade.length === 0 && (await db.select().from(samplesT).where(eq(samplesT.id, burst.id))).length === 0);

const there = "Ana: Can you send the notes by Wednesday?", late = "Sure, I will send them on Thursday.";
// Someone else, whose day of checks is whole.
const talk = createClient({ baseUrl: API, token: await signUp(`smoke-talk+${Date.now()}@inmargin.dev`) });
const alone = await talk.check({ text: late }), withIt = await talk.check({ text: late, context: there });
step("a conversation shows a wrong day; without one nothing is said", !alone.issues.some((i) => i.category === "context") && withIt.issues.some((i) => i.category === "context" && i.fix === "by Wednesday"), withIt.tone);
const drafts = await talk.reply({ conversation: there, native_language: "pt-BR" }), said = await talk.reply({ conversation: there, intent: "sim, na quarta" });
step("an answer to choose from, or the one asked for", drafts.replies.length === 3 && said.replies.length === 1 && said.replies[0]!.intent === "sim, na quarta", drafts.replies.map((r) => r.intent));

if (listening) {
  const all = () => [told.join("\n"), JSON.stringify(measured)] as const;
  const good = () => /New person: no\. \d+, from smoke/.test(all()[0]) && /kept a first text/.test(all()[0]) && measured.some((m) => m.event === "first_text") && measured.some((m) => m.event === "signup");
  for (let i = 0; i < 120 && !good(); i++) await Bun.sleep(250);
  step("key moments and facts go out, by number, with where people came from", good(), told.slice(0, 4));
  step("…and without a name, an email or a word written", !/smoke[\w+-]*@|Smoke|depend|Hi team/.test(all().join()) && new Set(told).size === told.length);
  step("who signed up isn't asked without the secret", (await fetch(`${process.env.AUTH_INTERNAL_URL ?? "http://localhost:41716"}/internal/signups?since=2020-01-01`)).status === 401);
  listening.stop(true);
}

// 5. a daily limit (only when the api runs with CHECK_DAILY_LIMIT): a sample sent without issues once the day's checks
// are used up is kept, never checked; one sent after they come back is.
const probe = await fetch(`${API}/v1/check`, { method: "POST", headers: { authorization: `Bearer ${await signUp(`smoke3+${Date.now()}@inmargin.dev`).then((t) => (quotaToken = t))}`, "content-type": "application/json" }, body: JSON.stringify({ text: "hello there" }) });
if (probe.headers.get("x-quota-limit")) {
  const q = createClient({ baseUrl: API, token: quotaToken });
  let res = probe;
  while (res.status !== 429) res = await fetch(`${API}/v1/check`, { method: "POST", headers: { authorization: `Bearer ${quotaToken}`, "content-type": "application/json" }, body: JSON.stringify({ text: "hello there" }) });
  const broke = await q.samples.create({ id: crypto.randomUUID(), text: "It depends of the budget, I'm agree.", source: "typing", captured_at: new Date().toISOString(), issues: null });
  await Bun.sleep(3000);
  step("out of checks: the sample is kept, unchecked", !broke.checked && !(await q.samples.get(broke.id)).checked);
  const redis = new (await import("ioredis")).default(process.env.REDIS_URL ?? "redis://localhost:41721");
  const who = (await q.me()).subject;
  await redis.del(`quota:${who}:${new Date().toISOString().slice(0, 10)}`);   // a new day
  redis.disconnect();
  const fresh = await q.samples.create({ id: crypto.randomUUID(), text: "It depends of the weather, I'm agree.", source: "typing", captured_at: new Date().toISOString(), issues: null });
  let after = fresh;
  for (let i = 0; i < 100 && !after.checked; i++) { await Bun.sleep(250); after = await q.samples.get(fresh.id); }
  step("checks back: a new sample is checked, the earlier one stays as it was", after.checked && !(await q.samples.get(broke.id)).checked);
  // Sent again on purpose (the same id), it is checked now.
  await q.samples.create({ id: broke.id, text: "It depends of the budget, I'm agree.", source: "typing", captured_at: new Date().toISOString(), issues: null });
  let replay = await q.samples.get(broke.id);
  for (let i = 0; i < 100 && !replay.checked; i++) { await Bun.sleep(250); replay = await q.samples.get(broke.id); }
  step("…and the same sample sent again is checked then", replay.checked);
} else {
  console.log("· no daily limit on this api: the quota steps are skipped (CHECK_DAILY_LIMIT=5 to run them)");
}

const anon = await fetch(`${API}/v1/me`);
step("no token → 401", anon.status === 401);
console.log("\nsmoke ok");
process.exit(0);
