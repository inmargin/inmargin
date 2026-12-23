// End to end on a real Mac or Windows PC: the dev app (inmargin Dev, its test door on :41718) watches the lab app (:41717) while
// keys are typed into each kind of text field. Checks what the app sees and draws, the hint card, applying a fix in
// the field, and that a sent message lands in the memory with what was done to each issue.
//   bun scripts/e2e.ts [native|textarea|editable…]
// Needs: the backend (scripts/dev.sh up), "inmargin Dev" and "inmargin Lab" open on the Mac, the app allowed in
// Accessibility, and both ports reachable here — scripts/mac.sh tunnel does that. No keyboard events are sent: the lab
// types into its own fields, so a test never types into another app.
import { createClient } from "@inmargin/sdk";
import { signUp } from "./signup";

// AUTH_URL / API_URL from .env.development / .env.local (Bun loads them): the addresses the Mac reaches the backend at.
const AUTH = process.env.AUTH_URL ?? "http://localhost:41710";
const API = process.env.API_URL ?? "http://localhost:41711";
const APPDOOR = process.env.APP_DOOR ?? "http://127.0.0.1:41718";
const LAB = process.env.LAB_DOOR ?? "http://127.0.0.1:41717";
// The Mac's lab by default; scripts/win.sh e2e points these at the Windows lab (lab/Lab.cs: an Edit, a RichEdit).
const FIELDS = process.argv.slice(2).length ? process.argv.slice(2) : (process.env.LAB_FIELDS ?? "native textarea editable").split(" ");
const SHOTS = process.env.SHOTS;
const LAB_APP = process.env.LAB_APP ?? "dev.inmargin.lab";
// chrome-textarea / chrome-editable: the same fields in a real Chromium (a Chrome of its own the lab opens).
const CHROME = process.env.CHROME_APP ?? "com.google.Chrome";
const appOf = (field: string) => (field.startsWith("chrome-") ? CHROME : LAB_APP);
let chromePid = 0;   // a folder on the Mac to screenshot into, when Screen Recording is allowed

let failures = 0;
const step = (name: string, ok: boolean, detail?: unknown) => {
  console.log(`${ok ? "✓" : "✗"} ${name}`, detail === undefined ? "" : typeof detail === "string" ? detail : JSON.stringify(detail));
  if (!ok) failures++;
  return ok;
};
const door = async (path: string, body?: unknown) => {
  const r = await fetch(`${APPDOOR}${path}`, body === undefined ? {} : { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) });
  return r.json() as Promise<any>;
};
const lab = async (path: string) => (await fetch(`${LAB}${path}`)).json() as Promise<any>;
const until = async <T>(what: () => Promise<T>, ok: (v: T) => boolean, ms = 15000): Promise<T> => {
  const end = Date.now() + ms;
  let v = await what();
  while (!ok(v) && Date.now() < end) { await Bun.sleep(200); v = await what(); }
  return v;
};

const st0 = await door("/state");
if (!step("the app is allowed in Accessibility", st0.trusted, st0.idle_reason)) process.exit(1);
await lab("/move?to=top");
if (FIELDS.some((f) => f.startsWith("chrome-"))) {
  chromePid = await lab("/chrome/open");
  // Chrome starting, the page loading and reporting (a first start can take a while).
  await until(() => lab("/send-button?f=chrome"), (r) => r.w > 0, 30000);
  await Bun.sleep(1000);
}
const tokens = await signUp(AUTH, API);
await door("/session", { ...tokens, api_url: API, auth_url: AUTH });
// Hints first and the plain count: the longest way through a mistake. The others are at the end.
await door("/settings", { paused: false, remember: true, excluded_sites: [], mode: "hint", margo: false, ui_language: "en", context_apps: {}, reply: false });   // a site left excluded would hide the lab's Chrome page
const im = createClient({ baseUrl: API, token: tokens.access_token });
step("the app is signed in", (await until(() => door("/state"), (s) => s.signed_in)).signed_in);

// Each run's own text: the app doesn't remember the same message twice (12 h), so a repeated run would send nothing.
const RUN = String(Date.now() % 100000);
const BASE = `Hi team, I'm agree with the plan but it will depend of the review ${RUN}`;
// Fields may turn ' into ’ as it is typed (macOS smart quotes): compare without quote styles.
const same = (a?: string, b?: string) => a !== undefined && b !== undefined && a.replace(/[‘’]/g, "'") === b.replace(/[‘’]/g, "'");
let lastTarget = "";
for (const field of FIELDS) {
  console.log(`\n── ${field}`);
  // Each field its own text too: the same message twice isn't remembered.
  const TEXT = `${BASE} ${field}`;
  await lab("/reset");
  // Bring the lab to the front and focus the field, until the app follows it (macOS can take a moment).
  // Bring the lab to the front, focus the field, type. On a Mac someone is also using, the keyboard can be taken
  // away mid-way: then again, up to three times (the app refuses to type anywhere but the lab).
  let s: any = null, empty: string | undefined;
  for (let attempt = 1; attempt <= 3; attempt++) {
    await lab("/reset");
    let active = "";
    for (let tries = 0; tries < 4 && active !== field; tries++) {
      await door("/front", appOf(field) === CHROME ? { pid: chromePid } : { bundle: LAB_APP });
      await lab(`/focus?f=${field}`);
      active = await until(() => lab(`/active?f=${field}`), (a) => a === field, 2500);
    }
    if (active !== field) continue;
    await Bun.sleep(300);
    s = await until(() => door("/state"), (s) => s.current?.bundle === appOf(field) && s.current.text.trim() === "", 3000);
    empty = s.current?.text;
    // The lab types into its field itself (its input path, no keyboard events: nothing can reach another app).
    await lab(`/type?f=${field}&text=${encodeURIComponent(TEXT)}`);
    s = await until(() => door("/state"), (s) => same(s.current?.text, TEXT), 8000);
    if (same(s.current?.text, TEXT)) break;
    console.log(`   attempt ${attempt}: lab has ${JSON.stringify(await lab(`/text?f=${field}`))}, app sees ${JSON.stringify(s.current?.text ?? s.idle_reason)}`);
  }
  step("an empty field reads as empty (not its placeholder)", empty?.trim() === "", empty);
  step("follows the lab's field, reads what is typed", same(s?.current?.text, TEXT), s?.current ? `${s.current.role}: ${s.current.text}` : s?.idle_reason);
  const typed: string = s.current?.text ?? TEXT;

  // Chromium's <textarea> on a Mac says where nothing is (no ranges, no caret, no runs): no underlines there, the badge and the
  // panel only.
  const placeless = field === "chrome-textarea" && process.env.TARGET !== "windows";
  s = await until(() => door("/state"), (s) => s.current?.status === "checked" && (placeless || s.paint.marks.length === s.current.issues.length), 20000);
  const issues: any[] = s.current?.issues ?? [];
  if (!step("checks after the pause", s.current?.status === "checked" && issues.length >= 2, issues.map((i) => `${i.original}→${i.fix}`))) {
    console.log("   state:", JSON.stringify({ status: s.current?.status, text: s.current?.text, last_check: s.last_check, last_error: s.last_error, idle: s.idle_reason }));
  }
  const frame = s.current?.frame;
  const rects: [number, any[]][] = s.current?.rects ?? [];
  const inside = (r: any) => frame && r.x >= frame.x - 2 && r.y >= frame.y - 2 && r.x + r.w <= frame.x + frame.w + 2 && r.y + r.h <= frame.y + frame.h + 2;
  if (placeless) {
    step("a field that tells no places: no underlines, the badge counts them all", s.paint.marks.length === 0 && s.paint.open === issues.length && !!s.windows.badge, { open: s.paint.open });
  } else {
  step("every issue has a place on screen, inside the field", rects.length === issues.length && rects.every(([, rs]) => rs.length > 0 && rs.every(inside)), rects.map(([n, rs]) => [n, rs.map((r: any) => [Math.round(r.x), Math.round(r.y), Math.round(r.w), Math.round(r.h)])]));
  step("the overlay paints them", s.paint.visible && s.paint.marks.length === issues.length && s.paint.open === issues.length);
  const near = (a: any, b: any) => a && b && ["x", "y", "w"].every((k) => Math.abs(a[k] - b[k]) < 2);
  step("the overlay window sits on the field", near(s.windows.overlay, frame), { overlay: s.windows.overlay, field: frame });
  const badge = s.windows.badge;
  step("the badge sits in the field's bottom right corner", badge && badge.x > frame.x + frame.w - 50 && badge.x + badge.w <= frame.x + frame.w && badge.y + badge.h <= frame.y + frame.h && badge.y > frame.y + frame.h - 40, badge);
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/${field}-1-underlines.png`, rect: [frame.x - 10, frame.y - 30, frame.w + 20, frame.h + 200] });

  }
  // The hint card: a hover opens it, its page draws it (and reports its height), the answer isn't in it yet.
  if (!placeless) {
  await door("/hover", { n: 0 });
  let card = await until(() => door("/state"), (s) => s.card && s.card.rect.h !== 140 && s.card_view?.issue, 4000);
  const v = card.card_view;
  const hovered = rects.find(([n]) => n === 0)?.[1][0];
  const cw = card.windows.card;
  const placed = hovered && cw && (Math.abs(cw.y - (hovered.y + hovered.h + 6)) < 2 || Math.abs(cw.y + cw.h - (hovered.y - 6)) < 2);
  step("a hover opens the hint card next to its words, drawn", !!v && !!cw && cw.h > 40 && cw.h < 400 && placed,
    { card: cw, words: hovered, hint: v?.issue?.[1]?.hint });
  }
  await Bun.sleep(800);   // a person reads the hint before reaching for the badge
  const opened = await door("/panel", {});
  const p0 = await until(() => door("/state"), (s) => s.card_view?.mode === "panel", 3000);
  if (p0.card_view?.mode !== "panel") console.log("   panel didn't open:", JSON.stringify(opened), JSON.stringify(p0.card), p0.current?.bundle, p0.idle_reason);
  // Its page draws, then reports its height, and it is placed again (on the main thread): wait for the window to be there.
  const card = await until(() => door("/state"), (s) => s.windows.card && s.card?.rect.h !== 320 && ["y", "h"].every((k) => Math.abs(s.windows.card[k] - s.card.rect[k]) < 2), 4000);
  const panel = card.windows.card;
  // Under the field, or above it when the screen ends first; right edges aligned (the badge's corner).
  const under = panel && Math.abs(panel.y - (frame.y + frame.h + 6)) < 2, over = panel && Math.abs(panel.y + panel.h - (frame.y - 6)) < 2;
  step("the badge opens the panel next to the field, right edges aligned, with every issue and the smoother version",
    card.card_view?.mode === "panel" && card.card_view.issues.length === issues.length && !!card.card_view.rewrite && panel
      && (under || over) && Math.abs(panel.x + panel.w - (frame.x + frame.w)) < 2 && panel.h !== 320,
    { panel, field: frame });
  await door("/panel", {});
  s = await until(() => door("/state"), (s) => !s.windows.card, 3000);
  step("closing the panel takes it off the screen", !s.windows.card, s.windows.card);

  // The writer asks for the answer to the first issue, applies it, and ignores the second.
  const agree = issues.findIndex((i) => /agree/i.test(i.original));
  const dep = issues.findIndex((i) => /depend/i.test(i.original));
  if (!step("found both planted mistakes", agree >= 0 && dep >= 0)) continue;
  await door("/action", { n: dep, action: "reveal" });
  s = await door("/state");
  step("reveal marks it", s.current.issues[dep].action === "revealed");
  const accepted = await door("/action", { n: agree, action: "accept" });
  const fixed = typed.replace(issues[agree].original, issues[agree].fix);
  const labText = await until(() => lab(`/text?f=${field}`), (t) => t === fixed, 4000);
  step("applying writes the fix into the field", labText === fixed, accepted.error ?? labText);
  s = await until(() => door("/state"), (s) => s.current?.text === fixed, 4000);
  step("…and the app follows it", s.current?.text === fixed && s.current.issues[agree].action === "accepted", s.current?.issues.map((i: any) => `${i.original}:${i.action}`));
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/${field}-2-applied.png`, rect: [frame.x - 10, frame.y - 30, frame.w + 20, frame.h + 200] });

  // "Wrong?": the writer says a suggestion is wrong; it goes from the field, and the server keeps it as a signal.
  const other = s.current?.issues.findIndex((i: any, n: number) => n !== agree && n !== dep && i.action === "none") ?? -1;
  if (other >= 0) {
    const r = await door("/action", { n: other, action: "report" });
    s = await until(() => door("/state"), (s) => s.current?.issues[other]?.action === "dismissed", 3000);
    step("Wrong? drops the suggestion (and reports it)", r === "ok" && s.current?.issues[other]?.action === "dismissed", r);
  }

  // Enter sends: the lab empties the field, the app sees it, the sample goes to the memory.
  const before = (await im.samples.list()).items.length;
  await door("/return", {});
  await lab(`/enter?f=${field}`);
  const sentLog = await until(() => lab("/sent"), (l) => l.length === 1, 4000);
  step("the lab sent it", sentLog.length === 1 && sentLog[0].text === fixed, sentLog);
  s = await until(() => door("/state"), (s) => s.pending === 0 && s.current?.text === "", 8000);
  const samples = await until(() => im.samples.list(), (p) => p.items.length > before, 25000);
  const sample = samples.items[0];
  step("the memory has it, as sent", sample?.text === fixed && sample.app === appOf(field), sample?.text);
  const acts = Object.fromEntries((sample?.issues ?? []).map((i) => [i.original, i.action]));
  step("with what was done to each issue", Object.values(acts).includes("accepted") && Object.values(acts).includes("revealed"), acts);

  // Line breaks, and versions bound to their text. Windows' Chrome fields are left out: a line break there is typed as
  // Return, which sends.
  if (process.env.TARGET === "windows" && field.startsWith("chrome")) continue;
  const ML = `Short first line, all fine here.\nIt will depend of the review ${RUN} ${field} lines`;
  const loose = (t?: string) => t?.replace(/\r\n?/g, "\n").replace(/[‘’]/g, "'").trim();
  const put = await door("/set-text", { into: appOf(field), text: ML });
  s = await until(() => door("/state"), (s) => loose(s.current?.text) === loose(ML) && s.current?.status === "checked" && s.current.issues.some((i: any) => /depend/i.test(i.original)), 20000);
  const n2 = (s.current?.issues ?? []).findIndex((i: any) => /depend/i.test(i.original));
  if (!step("a text on two lines is read and checked", n2 >= 0, put.error ?? s.current?.text)) continue;
  const asked = s.current.target;
  const want = ML.replace(s.current.issues[n2].original, s.current.issues[n2].fix);
  const r2 = await door("/action", { n: n2, action: "accept" });
  const onTwo = await until(() => lab(`/text?f=${field}`), (t) => loose(t) === loose(want), 4000);
  step("a fix on the second line lands on its words, and the line break stays", loose(onTwo) === loose(want), r2.error ?? JSON.stringify(onTwo));
  // A version asked for before the fix (the text then) isn't written over the text now; nor one for another field.
  const stale = await door("/use-version", { text: "SHOULD NOT BE WRITTEN", target: asked });
  const kept = await lab(`/text?f=${field}`);
  step("a version for the text as it was isn't written", !!stale.error && loose(kept) === loose(want), stale.error ?? kept);
  if (lastTarget) {
    const other = await door("/use-version", { text: "SHOULD NOT BE WRITTEN", target: lastTarget });
    step("…nor one asked in another field", !!other.error && loose(await lab(`/text?f=${field}`)) === loose(want), other.error);
  }
  // Typed after the version was written, before the app has even read it: the field isn't what the version was for.
  if (!field.startsWith("chrome")) {
    const fresh = (await door("/state")).current?.target;
    await door("/hold", { on: true });
    await lab(`/type?f=${field}&text=${encodeURIComponent(" and more")}`);
    const late = await door("/use-version", { text: "SHOULD NOT BE WRITTEN", target: fresh });
    await door("/hold", { on: false });
    const now = await lab(`/text?f=${field}`);
    step("a version isn't written over an edit the app hasn't seen yet", !!late.error && /\sand more/.test(now) && !now.includes("SHOULD NOT"), late.error ?? now);
  }
  // Changed between selecting the words of a fix and writing it (the lab types over the selection): the fix isn't
  // written, the edit stays.
  const MID = `It will depend of the plan ${RUN} ${field} mid`;
  await door("/set-text", { into: appOf(field), text: MID });
  s = await until(() => door("/state"), (s) => loose(s.current?.text) === loose(MID) && s.current?.status === "checked" && s.current.issues.some((i: any) => /depend/i.test(i.original)), 20000);
  await Bun.sleep(800);   // a web field settles after a whole new text (Chromium reads its block again)
  s = await door("/state");
  const n3 = (s.current?.issues ?? []).findIndex((i: any) => /depend/i.test(i.original) && i.action === "none");
  if (n3 >= 0) {
    await door("/write-delay", { ms: 3000 });
    const applying = door("/action", { n: n3, action: "accept" });
    await Bun.sleep(1500);   // the words are selected by now (a debug build on Windows takes its time), the write waits
    await lab(`/type?f=${field}&text=${encodeURIComponent(" typed meanwhile")}`);
    const r3 = await applying;
    await door("/write-delay", { ms: 0 });
    const t3 = await until(() => lab(`/text?f=${field}`), (t) => /typed meanwhile/.test(t), 3000);
    step("a field changed between selecting the words and writing the fix isn't written", !!r3.error && /typed meanwhile/.test(t3) && !/depend on/.test(t3), r3.error ?? t3);
  }
  lastTarget = (await door("/state")).current?.target ?? lastTarget;
  await lab("/reset");
}

/** The lab's native field in front and followed by the app (after Chrome was in front, it can take a few tries). */
async function focusLab() {
  for (let tries = 0; tries < 5; tries++) {
    await door("/front", { bundle: LAB_APP });
    await lab("/focus?f=native");
    const s = await until(() => door("/state"), (s) => s.current?.bundle === LAB_APP && s.current.role === "AXTextArea", 2500);
    if (s.current?.bundle === LAB_APP) return;
  }
}

// ── At the bottom of the screen, with the keyboard: the card flips above the words, shortcuts work through the issues.
if (FIELDS.includes("native")) {
  console.log("\n── bottom of the screen, shortcuts");
  await lab("/move?to=bottom");
  await lab("/reset");
  await focusLab();
  await lab(`/type?f=native&text=${encodeURIComponent(`${BASE} bottom`)}`);
  let s = await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.marks.length >= 2, 20000);
  const words = s.current.rects.find(([n]: [number]) => n === 0)?.[1][0];
  const screen = s.screens.find((r: any) => words && words.x >= r.x && words.x < r.x + r.w && words.y >= r.y && words.y < r.y + r.h);
  await door("/shortcut", { name: "open" });
  // Placed again once its page measured its height (on the main thread): wait until the window is where it was put.
  const settled = (s: any) => s.windows.card && s.card?.rect.h !== 140 && ["y", "h"].every((k) => Math.abs(s.windows.card[k] - s.card.rect[k]) < 2);
  s = await until(() => door("/state"), settled, 4000);
  const cw = s.windows.card;
  step("near the bottom, the card opens above its words, on screen", !!cw && !!screen && cw.y + cw.h <= words.y && cw.y >= screen.y && cw.y + cw.h <= screen.y + screen.h,
    { card: cw, words, screen });
  const [p0, total] = s.card_view?.position ?? [0, 0];
  step("⌃⌥I opened it pinned (at the caret's issue, or the first)", s.card?.pinned && p0 >= 1, s.card_view?.position);
  const after = (p: number) => (p % total) + 1;
  await door("/shortcut", { name: "next" });
  s = await until(() => door("/state"), (s) => s.card_view?.position?.[0] === after(p0), 3000);
  step("⌃⌥→ goes to the next issue", s.card_view?.position?.[0] === after(p0), s.card_view?.position);
  await door("/shortcut", { name: "prev" });
  s = await until(() => door("/state"), (s) => s.card_view?.position?.[0] === p0, 3000);
  const first = s.card_view?.issue;
  await door("/shortcut", { name: "primary" });
  s = await until(() => door("/state"), (s) => s.card_view?.issue?.[1]?.action === "revealed", 3000);
  step("⌃⌥↩ shows the answer", s.card_view?.issue?.[1]?.action === "revealed");
  await door("/shortcut", { name: "primary" });
  const applied = await until(() => lab("/text?f=native"), (t) => first && t.includes(first[1].fix), 4000);
  step("⌃⌥↩ again applies it", !!first && applied.includes(first[1].fix), applied);
  s = await until(() => door("/state"), (s) => s.card?.pinned && s.card_view?.issue && s.card_view.issue[0] !== first?.[0], 3000);
  step("…and the card moves on to the next issue", !!s.card_view?.issue && s.card_view.issue[0] !== first?.[0], s.card_view?.position);
  for (let k = 0; k < 6 && s.card; k++) {
    await door("/shortcut", { name: "ignore" });
    s = await until(() => door("/state"), (x) => !x.card || x.paint.open < s.paint.open, 3000);
  }
  step("⌃⌥⌫ ignores them one after another; nothing left, the card closes", !s.card && s.paint.open === 0, s.paint.open);
  // Fix all: every open fix at once, in the field.
  await lab("/reset");
  await lab(`/type?f=native&text=${encodeURIComponent(`${BASE} all`)}`);
  s = await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.open >= 2, 20000);
  const fixes = (s.current?.issues ?? []).filter((i: any) => i.action === "none");
  const fixedAll = await door("/fix-all", {});
  const text = await until(() => lab("/text?f=native"), (t) => fixes.every((i: any) => t.includes(i.fix)), 4000);
  s = await until(() => door("/state"), (s) => s.paint.open === 0, 3000);
  step("Fix all applies every fix in the field", fixedAll === fixes.length && fixes.every((i: any) => text.includes(i.fix)) && s.paint.open === 0, { fixedAll, text });
  await lab("/move?to=top");
}

// ── Pausing in an app from its panel, and back.
if (FIELDS.includes("native")) {
  console.log("\n── pause in an app");
  const pressOn = (id: string) => door("/eval", { label: "card", js: `document.getElementById(${JSON.stringify(id)}).dispatchEvent(new PointerEvent("pointerdown", { button: 0 }))` });
  await lab("/reset");
  await focusLab();
  await lab(`/type?f=native&text=${encodeURIComponent(`${BASE} pause`)}`);
  await until(() => door("/state"), (s) => s.current?.status === "checked", 20000);
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 5000);
  await Bun.sleep(300);   // the page draws it
  await pressOn("pause");
  let s = await until(() => door("/state"), (s) => !!s.notice && !s.current && !!s.windows.card, 5000);
  step("Pause in this app: nothing is read there, and the card says how to undo it", s.notice?.app === LAB_APP && !s.current && !!s.windows.card, { notice: s.notice, idle: s.idle_reason });
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/paused.png` });
  await Bun.sleep(300);
  await pressOn("undo");
  s = await until(() => door("/state"), (s) => !!s.current && !s.notice, 5000);
  step("Undo reads it again", s.current?.bundle === LAB_APP && !s.notice, s.idle_reason);

  // The panel under the icon in the menu bar: what it says of the app one was in, and its switches.
  const onTray = (js: string) => door("/eval", { label: "tray", js: `(async () => { ${js} })()` });
  const shotTray = async (name: string) => { if (SHOTS) { await Bun.sleep(700); await door("/screenshot", { path: `${SHOTS}/tray-${name}.png` }); } };
  await until(() => door("/state"), (s) => s.current?.status === "checked", 20000);
  await door("/tray", {});
  s = await until(() => door("/state"), (s) => !!s.windows.tray && !s.windows.badge && !s.windows.overlay, 5000);
  const [panel, screen] = [s.windows.tray, s.screens[0]];
  step("a click on the icon opens the panel, inside the screen and with nothing drawn around it", !!panel && panel.x >= screen.x && panel.x + panel.w <= screen.x + screen.w && !s.windows.badge && !s.windows.overlay, s.windows);
  step("it knows the app one was in, and the field is still there", s.front?.[1] === LAB_APP && s.current?.bundle === LAB_APP, { front: s.front, idle: s.idle_reason });
  await shotTray("open");
  await onTray(`document.getElementById("app-on").click()`);
  await until(() => door("/state"), (s) => s.tray_view?.front?.excluded, 5000);
  await shotTray("app-off");
  await onTray(`document.getElementById("app-on").click(); await new Promise((r) => setTimeout(r, 300)); document.getElementById("on").click()`);
  s = await until(() => door("/state"), (s) => s.paused && s.tray_view?.front?.excluded === false, 5000);
  step("its switches stop and start the app and everything", s.paused && s.tray_view?.front?.excluded === false, { paused: s.paused, front: s.tray_view?.front });
  await shotTray("paused");
  await onTray(`document.getElementById("on").click()`);
  await until(() => door("/state"), (s) => !s.paused, 5000);
  if (SHOTS) for (const l of ["pt", "es", "en"]) { await door("/settings", { ui_language: l }); await onTray("refresh()"); await shotTray(l); }
  await door("/tray", {});
  await focusLab();
  s = await until(() => door("/state"), (s) => !s.windows.tray && s.current?.bundle === LAB_APP, 5000);
  step("closed, the app one was in is read again", !s.windows.tray && s.current?.bundle === LAB_APP, { tray: s.windows.tray, idle: s.idle_reason });
  await door("/tray", {});
  await until(() => door("/state"), (s) => !!s.windows.tray, 5000);
  await onTray(`document.getElementById("settings").click()`);
  s = await until(() => door("/state"), (s) => !s.windows.tray && !!s.windows.settings, 5000);
  step("its Settings opens the window, and the panel goes", !s.windows.tray && !!s.windows.settings, s.windows);

  // Removing one app with a double click: the next one moves to where the second click lands, and must stay on the list.
  await door("/settings-window", {});
  await Bun.sleep(1500);   // a window just made loads its page
  const onSettings = (js: string) => door("/eval", { label: "settings", js: `(async () => { ${js} })()` });
  await onSettings(`go("blocked"); await invoke("exclude_app", { bundle: "com.example.gone", name: "Gone" }); await invoke("exclude_app", { bundle: "${LAB_APP}", name: "Lab" });
    const row = () => document.querySelector('#excluded [data-id="com.example.gone"]');
    while (!row() || !document.querySelector('#excluded [data-id="${LAB_APP}"]')) await new Promise((r) => setTimeout(r, 100));
    row().scrollIntoView({ block: "end" });   // not at the end of the page, where a shorter list scrolls it
    const { x, y, width, height } = row().getBoundingClientRect();
    for (const detail of [1, 2]) {
      document.elementFromPoint(x + width / 2, y + height / 2).dispatchEvent(new MouseEvent("click", { bubbles: true, detail }));
      await new Promise((r) => setTimeout(r, 250));
    }`);
  await Bun.sleep(3000);   // nothing to wait for: the lab must go on being excluded
  await focusLab();
  s = await until(() => door("/state"), (s) => /excluded/.test(s.idle_reason ?? ""), 3000);
  step("A double click on Remove removes one app, not the next one too", !s.current && /excluded/.test(s.idle_reason ?? ""), s.idle_reason || s.current?.bundle);
  await onSettings(`for (const bundle of ["com.example.gone", "${LAB_APP}"]) await invoke("include_app", { bundle });`);
}

// ── Pausing on a site from a browser's panel (the lab's Chrome page is on 127.0.0.1), and in Settings.
if (FIELDS.includes("chrome-textarea")) {
  console.log("\n── pause on a site");
  const SITE = "127.0.0.1";
  const pressOn = (id: string) => door("/eval", { label: "card", js: `document.getElementById(${JSON.stringify(id)}).dispatchEvent(new PointerEvent("pointerdown", { button: 0 }))` });
  const onSettings = (js: string) => door("/eval", { label: "settings", js: `(async () => { ${js} })()` });
  const inChrome = async () => {
    for (let tries = 0; tries < 4; tries++) {
      await door("/front", { pid: chromePid });
      await lab("/focus?f=chrome-textarea");
      const s = await until(() => door("/state"), (s) => s.current?.bundle === CHROME || /site/.test(s.idle_reason ?? ""), 2500);
      if (s.current?.bundle === CHROME || /site/.test(s.idle_reason ?? "")) return s;
    }
    return door("/state");
  };
  await door("/settings", { excluded_sites: [] });
  await lab("/reset");
  await inChrome();
  await lab(`/type?f=chrome-textarea&text=${encodeURIComponent(`${BASE} site`)}`);
  // This text, not the field's last one: that one is still "checked" for a moment, and the panel closes as it goes.
  await until(() => door("/state"), (s) => same(s.current?.text, `${BASE} site`) && s.current.status === "checked", 20000);
  await door("/panel", {});
  let s = await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 5000);
  await Bun.sleep(300);   // the page draws it
  step("a browser's panel offers to pause the site", s.card_view?.site === SITE, s.card_view?.site ?? s.idle_reason);
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/site-panel.png` });
  await pressOn("pause");
  s = await until(() => door("/state"), (s) => !!s.notice && !s.current, 5000);
  step("Pause on the site: nothing is read there, and the card says how to undo it", s.notice?.site === SITE && /site is excluded/.test(s.idle_reason ?? ""), { notice: s.notice, idle: s.idle_reason });
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/site-paused.png` });
  await Bun.sleep(300);
  await pressOn("undo");
  s = await until(() => door("/state"), (s) => s.current?.bundle === CHROME && !s.notice, 5000);
  step("Undo reads the site again", s.current?.bundle === CHROME && !s.notice, s.idle_reason);

  // The panel's Settings opens them, and the app goes on answering (on Windows it froze: a window made on the main thread).
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 5000);
  await Bun.sleep(300);   // the page draws it
  await pressOn("settings");
  await Bun.sleep(1500);
  const answers = await fetch(`${APPDOOR}/state`, { signal: AbortSignal.timeout(5000) }).then((r) => r.json()).catch(() => null);
  const settingsOpen = await fetch(`${APPDOOR}/eval`, { method: "POST", body: JSON.stringify({ label: "settings", js: "0" }), signal: AbortSignal.timeout(5000) }).then((r) => r.ok).catch(() => false);
  step("the panel's Settings opens them, and the app goes on answering", !!answers && !answers.card && settingsOpen, { answers: !!answers, card: answers?.card, settingsOpen });

  // Added in Settings (an address, kept as its host), then removed there.
  await door("/settings-window", {});
  await Bun.sleep(1500);   // a window just made loads its page
  await onSettings(`go("blocked"); document.getElementById("site").value = "http://${SITE}:41717/page?x=1"; document.getElementById("site-form").requestSubmit();
    while (!document.querySelector('#sites [data-site="${SITE}"]')) await new Promise((r) => setTimeout(r, 100));
    document.querySelector('#sites [data-site="${SITE}"]').scrollIntoView({ block: "center" });`);
  s = await inChrome();
  s = await until(() => door("/state"), (s) => /site is excluded/.test(s.idle_reason ?? ""), 4000);
  step("a site added in Settings isn't read", /site is excluded \(127\.0\.0\.1\)/.test(s.idle_reason ?? ""), s.idle_reason || s.current?.bundle);
  if (SHOTS) await door("/screenshot", { path: `${SHOTS}/site-settings.png` });
  await onSettings(`document.querySelector('#sites [data-site="${SITE}"]').dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 }));`);
  s = await inChrome();
  s = await until(() => door("/state"), (s) => s.current?.bundle === CHROME, 4000);
  step("…and removed there, it is read again", s.current?.bundle === CHROME && (await door("/state")).idle_reason === "", s.idle_reason);
  await door("/settings", { excluded_sites: [] });
  await lab("/reset");
}

// ── A text longer than its field: what is drawn stays on the part that is seen.
if (FIELDS.includes("native")) {
  console.log("\n── a text longer than its field");
  await lab("/reset");
  await focusLab();
  // Seen empty first, or it is still the last text being edited, with what was done to its issues.
  const seen = (await until(() => door("/state"), (s) => s.current?.text === "" && !!s.current.frame, 5000)).current?.frame;
  const LONG = `It will depend of the plan ${RUN}. ` + "We can talk about the rest of it tomorrow with everyone. ".repeat(8) + "Please explain me the steps.";
  await lab(`/type?f=native&text=${encodeURIComponent(LONG)}`);
  const s = await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.open === 2 && s.paint.marks.length === 1, 10000);
  const f = s.current?.frame, b = s.windows.badge;
  step("the field is the part that is seen", !!f && !!seen && Math.abs(f.h - seen.h) < 2, { empty: seen, long: f });
  step("the badge stays inside it", !!b && !!f && b.y >= f.y && b.y + b.h <= f.y + f.h, b);
  step("words scrolled out of it aren't underlined, but count", s.paint.marks.length === 1 && s.paint.open === 2, { marks: s.paint.marks.length, open: s.paint.open });
  await lab("/reset");
}

// ── When it checks: only when asked (⌃⌥I) if the person wants so; and numbers, never by themselves.
if (FIELDS.includes("native")) {
  console.log("\n── only when asked");
  const typed = async (text: string) => {
    await lab("/reset"); await focusLab();
    await until(() => door("/state"), (s) => s.current?.text === "", 4000);
    await lab(`/type?f=native&text=${encodeURIComponent(text)}`);
    await until(() => door("/state"), (s) => same(s.current?.text, text), 4000);
    await Bun.sleep(2500);   // nothing to wait for: it must not be checked by itself
    return door("/state");
  };
  await door("/settings", { check: "shortcut" });
  let s = await typed(`It will depend of the review ${RUN} asked`);
  step("with only ⌃⌥I, a pause in typing checks nothing", s.current?.status === "typing" && s.paint.open === 0, s.current?.status);
  await door("/shortcut", { name: "open" });
  s = await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.open >= 1, 15000);
  step("…and ⌃⌥I checks it", s.current?.status === "checked" && s.paint.open >= 1, s.current?.status);
  await door("/settings", { check: "pause" });
  s = await typed(`Room 12, 2027-03-12 14:00-15:30, #${RUN}`);
  step("dates and numbers aren't checked by themselves", s.current?.status === "typing", s.current?.status);
  await lab("/reset");
}

// ── The other ways: the fix at once, Margo in the corner, fixed by itself and undone, and the conversation above the field.
if (FIELDS.includes("native") && process.env.TARGET !== "windows") {
  console.log("\n── one click, Margo, by itself, the conversation");
  const shot = async (name: string) => { if (SHOTS) { await Bun.sleep(500); await door("/screenshot", { path: `${SHOTS}/new-${name}.png` }); } };
  const write = async (text: string, field = "native") => {
    await lab("/reset");
    if (field === "native") await focusLab(); else { await door("/front", { bundle: LAB_APP }); await lab(`/focus?f=${field}`); }
    await until(() => door("/state"), (s) => s.current?.text?.trim() === "", 4000);
    await lab(`/type?f=${field}&text=${encodeURIComponent(text)}`);
    return until(() => door("/state"), (s) => same(s.current?.text, text) && s.current.status === "checked" && s.paint.marks.length >= s.paint.open, 20000);
  };
  await door("/settings", { mode: "fix", margo: true });
  let s = await write(`I'm agree, it will depend of the review ${RUN} once`);
  const f = s.current.frame, b = (await until(() => door("/state"), (s) => !!s.windows.badge, 3000)).windows.badge;
  step("Margo stands on the field's lower edge when something is wrong", s.paint.corner === "found" && b && Math.abs(b.y + b.h - f.y - f.h) < 2 && b.h <= f.h, { corner: s.paint.corner, b, f });
  await door("/shortcut", { name: "open" });
  s = await until(() => door("/state"), (s) => !!s.card_view?.issue && !!s.windows.card, 4000);
  const first = s.card_view?.issue?.[1];
  await shot("card");
  await door("/shortcut", { name: "primary" });
  let text = await until(() => lab("/text?f=native"), (t) => first && t.includes(first.fix), 4000);
  step("the fix goes in at the first press, no answer to ask for", !!first && text.includes(first.fix), text);
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 4000);
  await shot("panel");
  await door("/panel", {});
  await door("/fix-all", {});
  s = await until(() => door("/state"), (s) => s.paint.corner === "good", 3000);
  step("nothing left: she smiles…", s.paint.corner === "good", s.paint.corner);
  s = await until(() => door("/state"), (s) => s.paint.corner === "nothing" && !s.windows.badge, 6000);
  step("…and goes", s.paint.corner === "nothing" && !s.windows.badge, { corner: s.paint.corner, badge: s.windows.badge });
  s = await write(`The deploy went fine ${RUN}`);
  step("she doesn't come for a text with nothing to say", s.paint.corner === "nothing" && !s.windows.badge, s.paint.corner);
  s = await write(`I asked for this yesterday ${RUN}. Where is it?`);
  step("a text that could land badly worries her, and says how it sounds", s.paint.corner === "worry" && /impatient/.test(s.current.tone ?? ""), { corner: s.paint.corner, tone: s.current.tone });
  await shot("tone");

  await door("/settings", { mode: "auto" });
  const AUTO = `It will depend of the review ${RUN} alone`;
  await lab("/reset"); await focusLab();
  await lab(`/type?f=native&text=${encodeURIComponent(AUTO)}`);
  text = await until(() => lab("/text?f=native"), (t) => t.includes("depend on"), 15000);
  step("a plain mistake is fixed by itself", text === AUTO.replace("depend of", "depend on"), text);
  s = await until(() => door("/state"), (s) => s.paint.marks.some((m: any) => m.auto), 3000);
  const n = s.current.issues.findIndex((i: any) => i.auto);
  step("it stays marked, and the caret is where it was", n >= 0 && s.paint.marks.length === 1 && s.current.selection?.[0] === AUTO.length, { marks: s.paint.marks, selection: s.current.selection });
  await door("/hover", { n });
  await until(() => door("/state"), (s) => !!s.windows.card, 3000);
  await shot("auto");
  const undone = await door("/action", { n, action: "undo" });
  text = await until(() => lab("/text?f=native"), (t) => t.includes("depend of"), 4000);
  await Bun.sleep(2500);   // nothing to wait for: it must not be fixed again
  step("undone, the words are back and stay", text === AUTO && (await lab("/text?f=native")) === AUTO, undone.error ?? text);

  for (const field of ["textarea", "editable"]) {
    const TEXT = `It will depend of the review ${RUN} ${field} alone`;
    await lab("/reset"); await door("/front", { bundle: LAB_APP }); await lab(`/focus?f=${field}`);
    await until(() => door("/state"), (s) => s.current?.text?.trim() === "", 4000);
    await lab(`/type?f=${field}&text=${encodeURIComponent(TEXT)}`);
    text = await until(() => lab(`/text?f=${field}`), (t) => t.includes("depend on"), 15000);
    step(`…also in a web page's ${field}`, text.trim() === TEXT.replace("depend of", "depend on"), text);
  }

  await door("/settings", { mode: "fix", context_apps: {}, reply: true });
  await lab(`/talk?text=${encodeURIComponent("Ana: Can you send the notes by Wednesday?")}`);
  const LATE = `Sure, I will send them on Thursday ${RUN}`;
  s = await write(LATE, "editable");
  step("an app that isn't switched on: the conversation isn't used, and no answer is offered", !s.current?.issues.some((i: any) => i.category === "context") && !!(await door("/reply", {})).error, s.current?.issues);
  await door("/settings", { context_apps: { [LAB_APP]: "Lab" } });
  await lab("/reset");
  s = await until(() => door("/state"), (s) => s.paint.corner === "reply" && !!s.windows.badge, 6000);
  step("switched on: an empty message field offers to help answer", s.paint.corner === "reply" && !!s.windows.badge, { corner: s.paint.corner, role: s.current?.role });
  const talk = await door("/conversation");
  step("the conversation is the text above the field", /by Wednesday\?/.test(talk.text ?? "") && !/Send$/.test(talk.text ?? ""), talk);
  await shot("reply-button");
  await door("/panel", {});
  s = await until(() => door("/state"), (s) => s.card_view?.mode === "reply" && !!s.windows.card, 4000);
  const d = await door("/reply", {});
  await Bun.sleep(1500);
  await shot("reply");
  step("three answers to choose from", s.card_view?.mode === "reply" && d.replies?.length === 3, d.error ?? d.replies);
  const put = await door("/use-version", { text: d.replies?.[0]?.text, target: d.target });
  text = await until(() => lab("/text?f=editable"), (t) => t.trim() === d.replies?.[0]?.text, 4000);
  step("the one chosen goes into the empty field, and nothing is sent", text.trim() === d.replies?.[0]?.text && (await lab("/sent")).length === 0, put.error ?? text);
  s = await write(LATE + " again", "editable");
  const day = s.current?.issues.find((i: any) => i.category === "context");
  step("a day that isn't the one asked for is marked", day?.fix === "by Wednesday", s.current?.issues);
  if (SHOTS) {
    for (const l of ["pt", "en", "es"]) {
      await door("/settings", { ui_language: l });
      await door("/settings-window", {}); await Bun.sleep(1500);
      if (l === "pt") {
        s = await until(() => door("/state"), (s) => !s.windows.badge && !s.windows.overlay, 3000);
        step("nothing is drawn over our own window", !s.windows.badge && !s.windows.overlay && !!s.current, { badge: s.windows.badge, overlay: s.windows.overlay });
      }
      for (const page of ["home", "writing", "context", "blocked", "settings"]) { await door("/eval", { label: "settings", js: `state().then(() => { localize(); refresh(); go("${page}"); })` }); await shot(`window-${l}-${page}`); }
      await door("/eval", { label: "settings", js: "window.close()" });
      await door("/welcome", {}); await Bun.sleep(1200);
      for (let at = 0; at < 4; at++) { await shot(`welcome-${l}-${at}`); if (at < 3) await door("/eval", { label: "welcome", js: `document.getElementById("next").click()` }); }
      await door("/eval", { label: "welcome", js: "window.close()" });
    }
  }
  await lab("/talk?text=");
  await door("/settings", { mode: "hint", margo: false, ui_language: "en", context_apps: {}, reply: false });
  await lab("/reset");
}

// ── Sending with the mouse: a click on a button right before the field empties counts like Return. The test can't
// click (no events into the system stream), so it checks what can go wrong: the hit test sees the lab's Send button as a
// button, and the text field next to it as not one.
for (const where of ["native", ...(process.env.TARGET === "windows" ? [] : ["web"]), ...(chromePid ? ["chrome"] : [])]) {
  if (where === "chrome") await door("/front", { pid: chromePid }); else await focusLab();
  const b = await until(() => lab(`/send-button?f=${where}`), (r) => r.w > 0, 5000);
  // A web view may time out on the first question, while it builds its accessibility tree.
  const on = await until(() => door("/button-at", { x: b.x + b.w / 2, y: b.y + b.h / 2 }), (v) => v === true, 5000);
  // native: the text field to its left; the pages: the contenteditable above it
  const off = await door("/button-at", where === "native" ? { x: b.x - 60, y: b.y + b.h / 2 } : { x: b.x + 20, y: b.y - 30 });
  step(`${where}: a Send button is a button to the hit test`, on === true, b);
  step(`${where}: the text field next to it is not`, off === false, off);
}

// ── What the memory keeps: not another language, not the same message twice; typos are caught.
if (FIELDS.includes("native")) {
  console.log("\n── memory hygiene, typos");
  const count = async () => (await im.samples.list({ limit: 200 })).items.length;
  const send = async (text: string) => {
    await lab("/reset");
    await focusLab();
    await lab(`/type?f=native&text=${encodeURIComponent(text)}`);
    return until(() => door("/state"), (s) => ["checked", "idle"].includes(s.current?.status) && s.current?.text?.length >= text.length - 2, 20000);
  };
  let n0 = await count();
  // Any language: Portuguese is checked as Portuguese, and remembered as such.
  let s = await send(`Fazem dois anos que eu trabalho nesse projeto com vocês ${RUN}.`);
  const ptIssues = (s.current?.issues ?? []).map((i: any) => `${i.original}→${i.fix}`);
  step("Portuguese is detected and checked too", s.current?.status === "checked" && s.current?.language === "pt", { language: s.current?.language, issues: ptIssues });
  await door("/return", {}); await lab("/enter?f=native");
  await until(count, (n) => n === n0 + 1, 15000);
  const pt = (await im.samples.list({ language: "pt" })).items;
  step("…and remembered as Portuguese", pt.length === 1 && pt[0]!.text.startsWith("Fazem"), pt.map((x) => x.language));
  n0 = await count();
  // Clearing a field (no Return) is not sending.
  await send(`Never mind, I will write this later ${RUN}.`);
  await lab("/reset");
  await Bun.sleep(2500);
  step("a field cleared without Return is not remembered", (await count()) === n0);

  const TYPOS = `I will send teh report tomorow morning to the whole team ${RUN}.`;
  s = await send(TYPOS);
  const typos = (s.current?.issues ?? []).filter((i: any) => i.category === "spelling").map((i: any) => i.original);
  step("typos are caught", typos.includes("teh") && typos.includes("tomorow"), typos);
  await door("/return", {}); await lab("/enter?f=native");
  await until(count, (n) => n === n0 + 1, 15000);
  s = await send(TYPOS);
  await door("/return", {}); await lab("/enter?f=native");
  await Bun.sleep(3000);
  step("the same message twice is remembered once", (await count()) === n0 + 1);
}

// ── The dictionary: a term added from the card is left alone by the model, the system's spell checker, and the versions.
if (FIELDS.includes("native")) {
  console.log("\n── dictionary");
  const write = async (text: string) => {
    await lab("/reset");
    await focusLab();
    await lab(`/type?f=native&text=${encodeURIComponent(text)}`);
    return until(() => door("/state"), (s) => s.current?.text === text && s.current.status === "checked" && s.paint.marks.length === s.paint.open, 20000);
  };
  const open = (s: any): string[] => (s.current?.issues ?? []).filter((i: any) => i.action === "none").map((i: any) => i.original);
  const shot = async (name: string) => { if (SHOTS) { await Bun.sleep(500); await door("/screenshot", { path: `${SHOTS}/dictionary-${name}.png` }); } };
  // "hompp" is flagged by the model (fake.ts), "fechoo" only by the system's spell checker.
  const text = `The hompp and the fechoo will depend of the plan ${RUN}`;
  let s = await write(text);
  step("two names and a mistake are marked", ["hompp", "fechoo", "depend of"].every((w) => open(s).includes(w)), open(s));
  for (const name of ["hompp", "fechoo"]) {
    const n = s.current.issues.findIndex((i: any) => i.original === name);
    await door("/hover", { n });
    s = await until(() => door("/state"), (s) => s.card_view?.issue?.[0] === n && !!s.windows.card, 4000);
    step(`the card offers to add “${name}”`, s.card_view?.terms?.[n] === name, s.card_view?.terms);
    await shot(`card-${name}`);
    await door("/eval", { label: "card", js: `document.querySelector('[data-a="dictionary"]').dispatchEvent(new PointerEvent("pointerdown", { button: 0 }))` });
    s = await until(() => door("/state"), (s) => s.current?.status === "checked" && !open(s).includes(name), 20000);
    step(`added, “${name}” isn't marked any more`, s.current?.status === "checked" && !open(s).includes(name), open(s));
  }
  step("the mistake beside them still is", open(s).join() === "depend of", open(s));
  step("“Natural” keeps them", s.current?.rewrite === text.replace("depend of", "depend on"), s.current?.rewrite);
  const formal = await door("/version", { tone: "formal" });
  step("…and so does a tone", formal.text?.includes("hompp and the fechoo"), formal);
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 4000);
  step("no term is offered for “depend of”", Object.keys((await door("/state")).card_view?.terms ?? { x: 1 }).length === 0);
  await shot("panel");
  await door("/panel", {});
  s = await write(`Ask the hompp about fechoo tomorrow ${RUN}`);
  step("nor are they in another text", open(s).length === 0 && s.current?.status === "checked", open(s));
  // Removed in the web app: the next sync (a minute) brings them back, with no typing.
  for (const t of (await im.dictionary.list()).items) await im.dictionary.delete(t.id);
  s = await until(() => door("/state"), (s) => ["hompp", "fechoo"].every((w) => open(s).includes(w)), 75000);
  step("removed, they are marked again", ["hompp", "fechoo"].every((w) => open(s).includes(w)), open(s));
  // Added from the open panel: the versions it already shows had the term changed, and "Use this version" writes them.
  const press = (selector: string) => door("/eval", { label: "card", js: `document.querySelector('${selector}').dispatchEvent(new PointerEvent("pointerdown", { button: 0 }))` });
  for (const tone of ["fixes", "natural", "formal"]) {
    for (const t of (await im.dictionary.list()).items) await im.dictionary.delete(t.id);
    await until(() => door("/state"), (s) => s.dictionary?.length === 0, 75000);
    s = await write(`The hompp is teh best ${RUN} ${tone}`);
    const n = s.current.issues.findIndex((i: any) => i.original === "hompp");
    await door("/panel", {});
    await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 4000);
    await Bun.sleep(500);
    await press(`[data-tone="${tone}"]`);
    await Bun.sleep(1500);   // the version is written
    await press(`[data-n="${n}"][data-a="dictionary"]`);
    await until(() => door("/state"), (s) => s.current?.status === "checked" && !open(s).includes("hompp"), 20000);
    await Bun.sleep(1500);
    await shot(`version-${tone}`);
    await press("#rw");
    const now = await until(() => lab("/text?f=native"), (t: string) => !t.includes("teh"), 5000);
    step(`added from the panel, the term stays in “${tone}”`, now.includes("The hompp is the best"), now);
    if ((await door("/state")).windows.card) await door("/panel", {});
  }
  // An ignored issue isn't fixed in "Fixed" either, though the version was already shown.
  s = await write(`It will depend of teh plan ${RUN}`);
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 4000);
  await Bun.sleep(500);
  await press('[data-tone="fixes"]');
  const dep = s.current.issues.findIndex((i: any) => i.original === "depend of");
  await press(`[data-n="${dep}"][data-a="dismiss"]`);
  await until(() => door("/state"), (s) => !open(s).includes("depend of"), 5000);
  if (!(await door("/state")).card) await door("/panel", {});
  await Bun.sleep(1000);
  await press("#rw");
  const ignored = await until(() => lab("/text?f=native"), (t: string) => !t.includes("teh"), 5000);
  step("an ignored issue stays as written in “Fixed”", ignored.includes("depend of the plan"), ignored);
  await lab("/reset");
}

// ── Every fix at once, in each kind of field, and a check that keeps up with who goes on typing. In a chat editor as
// Slack's (chrome-slack) there are a mention and an emoji between the mistakes: they must still be there after.
for (const field of FIELDS) {
  console.log(`\n── fix all, and typing on: ${field}`);
  await door("/settings", { mode: "fix", check: "pause" });
  const plain = (t?: string) => (t ?? "").replace(/[‘’]/g, "'").replace(/\s/g, " ").trim();
  const start = async (text: string) => {
    await lab("/reset");
    for (let tries = 0, active = ""; tries < 4 && active !== field; tries++) {
      await door("/front", appOf(field) === CHROME ? { pid: chromePid } : { bundle: LAB_APP });
      await lab(`/focus?f=${field}`);
      active = await until(() => lab(`/active?f=${field}`), (a) => a === field, 2500);
    }
    await until(() => door("/state"), (s) => s.current?.bundle === appOf(field) && s.current.text.trim() === "", 4000);
    await lab(`/type?f=${field}&text=${encodeURIComponent(text)}`);
  };
  const between = field === "chrome-slack" ? "@Ana :tada: " : "";
  const bad = (k: number) => `I'm agree with teh plan ${RUN}${k} ${between}but it will depend of the review, please explain me teh rest tomorow`;
  const good = (k: number) => `I agree with the plan ${RUN}${k} ${between}but it will depend on the review, please explain to me the rest tomorrow`;
  const results: string[] = [];
  for (let k = 0; k < 4; k++) {
    await start(bad(k));
    await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.open >= 6, 20000);
    let r: any;
    if (k < 3) r = await door("/fix-all", {});
    else {
      // From the panel, pressed twice in a row: written once.
      await door("/panel", {});
      await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 4000);
      await Bun.sleep(300);   // the page draws it
      await door("/eval", { label: "card", js: `(() => { const b = document.getElementById("all"), press = () => b.dispatchEvent(new PointerEvent("pointerdown", { button: 0 })); press(); press(); })()` });
      await Bun.sleep(1500);   // nothing to wait for: a second write would come after the first
    }
    const now = await until(() => lab(`/text?f=${field}`), (t) => plain(t) === good(k), 3000);
    if (plain(now) !== good(k)) results.push(`${JSON.stringify(now)} ${r.error ?? r}`);
    await until(() => door("/state"), (s) => s.paint.open === 0, 3000);
    const left = (await door("/state")).paint.open;
    if (left) results.push(`${left} still marked`);
  }
  step("Fix all fixes everything, four times out of four", results.length === 0, results.join(" | "));

  await start(`I'm agree with teh plan ${RUN} on`);
  await until(() => door("/state"), (s) => s.current?.status !== "typing", 5000);
  await lab(`/type?f=${field}&text=${encodeURIComponent(" and it will depend of you")}`);
  const s = await until(() => door("/state"), (s) => /depend of you/.test(plain(s.current?.text)) && s.current.status === "checked" && s.paint.open >= 3, 10000);
  step("typing on: what was added is checked too", s.current?.status === "checked" && s.paint.open === 3, { status: s.current?.status, open: s.paint.open });
  // A word that goes on isn't the one that was marked.
  await start(`We will talk tomorrow ${RUN} teh`);
  await until(() => door("/state"), (s) => s.current?.status === "checked" && s.paint.open === 1, 10000);
  await door("/panel", {});
  await until(() => door("/state"), (s) => s.card_view?.mode === "panel", 3000);
  await lab(`/type?f=${field}&text=m`);
  const gone = await until(() => door("/state"), (s) => /tehm$/.test(plain(s.current?.text)) && !s.card, 3000);
  step("typing takes away what was said of the text before", !gone.card && !gone.current?.issues.some((i: any) => i.original === "teh"), { card: gone.card, issues: gone.current?.issues });
  await lab("/reset");
}
await door("/settings", { mode: "hint", margo: false });

// ── A version over a message with a link, two mentions and an empty line (Slack's): all stay, and it doesn't take long.
if (FIELDS.includes("chrome-slack")) {
  console.log("\n── a version over a message with a link and mentions");
  const slow: number[] = [], wrong: string[] = [];
  for (let k = 0; k < 4; k++) {
    const line = `Take a look, it will depend of the review ${RUN}${k} so tell me what you think about something like this`;
    const better = `Take a look. It will depend on the review ${RUN}${k} so tell me what you think about doing something like this?`;
    await lab("/reset");
    for (let tries = 0, active = ""; tries < 4 && active !== "chrome-slack"; tries++) {
      await door("/front", { pid: chromePid });
      await lab("/focus?f=chrome-slack");
      active = await until(() => lab("/active?f=chrome-slack"), (a) => a === "chrome-slack", 2500);
    }
    await lab(`/type?f=chrome-slack&text=${encodeURIComponent(`note:${line}`)}`);
    const s = await until(() => door("/state"), (s) => s.current?.text.includes(line) && s.current.status === "checked", 20000);
    // Without the invisible characters around the mentions: a model's answer doesn't have them.
    const text = (s.current?.text ?? "").replaceAll("\ufeff", "").replace(line, better);
    const t0 = Date.now();
    const r = await door("/use-version", { text, target: s.current?.target });
    slow.push(Date.now() - t0);
    const now = await until(() => lab("/text?f=chrome-slack"), (t) => t.replace(/\s/g, " ").endsWith(better), 3000);
    const kept = await until(() => lab("/chrome/kept"), (t) => t === "1,2,4", 1500);
    if (r !== "ok" || !now.replace(/\s/g, " ").endsWith(better) || kept !== "1,2,4") wrong.push(`${r.error ?? r} ${JSON.stringify(now)} ${kept}`);
  }
  step("a version changes its words and keeps the link, the mentions and the empty line, four times out of four", wrong.length === 0, wrong.join(" | "));
  step("…in under two seconds each (a paste lands 250 ms late here)", slow.every((ms) => ms < 2000), slow);
  await lab("/reset");
}

// ── Fixes one after another in a browser field: Chromium shows a new selection a moment after taking it, and a fix
// written by a single quick look failed about half the time on Windows. One try can't tell; six can.
for (const field of FIELDS.filter((f) => f === "chrome-textarea" || f === "chrome-editable")) {
  console.log(`\n── fixes in a row: ${field}`);
  const results: string[] = [];
  const written = async (k: number | string) => {
    await lab("/reset");
    for (let tries = 0, active = ""; tries < 4 && active !== field; tries++) {
      await door("/front", { pid: chromePid });
      await lab(`/focus?f=${field}`);
      active = await until(() => lab(`/active?f=${field}`), (a) => a === field, 2500);
    }
    const text = `It will depend of the plan ${RUN} ${field.slice(7)} ${k}`;
    await lab(`/type?f=${field}&text=${encodeURIComponent(text)}`);
    const s = await until(() => door("/state"), (s) => s.current?.text === text && s.current.status === "checked", 20000);
    return { text, n: (s.current?.issues ?? []).findIndex((i: any) => i.original === "depend of") };
  };
  for (let k = 1; k <= 6; k++) {
    const { text, n } = await written(k);
    const r = await door("/action", { n, action: "accept" });
    const want = text.replace("depend of", "depend on");
    const now = await until(() => lab(`/text?f=${field}`), (t) => t === want, 3000);
    results.push(now === want ? "ok" : r.error ?? now);
  }
  step("every fix is written", results.every((r) => r === "ok"), results);
  // Typed over while the fix waits to be written: waiting for the selection must not turn into writing anyway.
  const { n } = await written("mid");
  await door("/write-delay", { ms: 3000 });
  const applying = door("/action", { n, action: "accept" });
  await Bun.sleep(1500);
  await lab(`/type?f=${field}&text=${encodeURIComponent(" typed meanwhile")}`);
  const r = await applying;
  await door("/write-delay", { ms: 0 });
  const now = await lab(`/text?f=${field}`);
  step("…but not over what was typed meanwhile", n >= 0 && !!r.error && /typed meanwhile/.test(now) && !/depend on/.test(now), r.error ?? now);
  await lab("/reset");
}

// ── Both in one browser field: a term in the dictionary, then the site paused and read again (the term stays left alone).
for (const field of FIELDS.filter((f) => f === "chrome-textarea" || f === "chrome-editable")) {
  console.log(`\n── dictionary and a paused site: ${field}`);
  const SITE = "127.0.0.1";
  const press = (selector: string) => door("/eval", { label: "card", js: `document.querySelector('${selector}').dispatchEvent(new PointerEvent("pointerdown", { button: 0 }))` });
  const open = (s: any): string[] => (s.current?.issues ?? []).filter((i: any) => i.action === "none").map((i: any) => i.original);
  const terms = async () => (await im.dictionary.list()).items.map((t) => t.term);
  const shot = async (name: string) => { if (SHOTS) { await Bun.sleep(500); await door("/screenshot", { path: `${SHOTS}/both-${field}-${name}.png` }); } };
  const panel = async () => {
    await door("/panel", {});
    const s = await until(() => door("/state"), (s) => s.card_view?.mode === "panel" && !!s.windows.card, 5000);
    await Bun.sleep(500);   // the page draws it
    return s;
  };
  await door("/settings", { excluded_sites: [] });
  for (const t of (await im.dictionary.list()).items) await im.dictionary.delete(t.id);
  await until(() => door("/state"), (s) => s.dictionary?.length === 0, 75000);
  await lab("/reset");
  for (let tries = 0, active = ""; tries < 4 && active !== field; tries++) {
    await door("/front", { pid: chromePid });
    await lab(`/focus?f=${field}`);
    active = await until(() => lab(`/active?f=${field}`), (a) => a === field, 2500);
  }
  const text = `The hompp will depend of the plan ${RUN} ${field.slice(7)}`;
  await lab(`/type?f=${field}&text=${encodeURIComponent(text)}`);
  let s = await until(() => door("/state"), (s) => s.current?.text === text && s.current.status === "checked", 20000);
  step("a name and a mistake are marked", ["hompp", "depend of"].every((w) => open(s).includes(w)), open(s));
  s = await panel();
  const n = s.current.issues.findIndex((i: any) => i.original === "hompp");
  step("one panel offers the dictionary and the pause", s.card_view?.terms?.[n] === "hompp" && s.card_view?.site === SITE, { terms: s.card_view?.terms, site: s.card_view?.site });
  await shot("1-panel");
  await press(`[data-n="${n}"][data-a="dictionary"]`);
  s = await until(() => door("/state"), (s) => s.current?.status === "checked" && !open(s).includes("hompp"), 20000);
  step("added, the term isn't marked; the mistake is", s.current?.status === "checked" && !open(s).includes("hompp") && open(s).includes("depend of"), open(s));
  await shot("2-added");

  if (!(await door("/state")).windows.card) await panel();
  await press("#pause");
  s = await until(() => door("/state"), (s) => !!s.notice && !s.current, 5000);
  step("paused, the field isn't read", !s.current && /site is excluded/.test(s.idle_reason ?? "") && !s.paint.visible, { idle: s.idle_reason, marks: s.paint.marks.length });
  await shot("3-paused");
  const kept = (await im.samples.list({ limit: 200 })).items.length;
  const more = " and teh hompp";   // written while paused: nothing may see it until the site is read again
  await lab(`/type?f=${field}&text=${encodeURIComponent(more)}`);
  await Bun.sleep(3000);
  s = await door("/state");
  step("…nor what is written meanwhile", !s.current && /site is excluded/.test(s.idle_reason ?? "") && !JSON.stringify(s).includes("teh hompp"), s.idle_reason);
  step("…and nothing is kept", (await im.samples.list({ limit: 200 })).items.length === kept);
  step("the dictionary keeps the term", (await terms()).join() === "hompp", await terms());

  step("the card still offers Undo", !!s.notice, s.notice);
  await press("#undo");
  s = await until(() => door("/state"), (s) => s.current?.status === "checked" && s.current.text.includes("teh"), 20000);
  step("Undo reads the field again, as it is now", s.current?.bundle === CHROME && s.current.text.includes("depend of") && s.current.text.includes("teh hompp"), s.current?.text ?? s.idle_reason);
  step("the term still isn't marked, the mistakes are", !open(s).includes("hompp") && ["depend of", "teh"].every((w) => open(s).includes(w)), open(s));
  await panel();
  await shot("4-undone");
  await door("/panel", {});
  for (const t of (await im.dictionary.list()).items) await im.dictionary.delete(t.id);
  await lab("/reset");
}

const patterns = await im.patterns.list({});
step("\npatterns build up across fields", patterns.items.some((p) => p.count >= FIELDS.length), patterns.items.map((p) => `${p.key} ×${p.count}`));
await door("/session/restore", {});   // the person's own sign-in back
if (chromePid) await lab("/chrome/close");   // it is the person's Chrome app: don't leave ours in its place
console.log(failures ? `\n${failures} failed` : "\ne2e ok");
process.exit(failures ? 1 : 0);
