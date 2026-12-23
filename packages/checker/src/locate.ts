// Models are bad at counting characters: they quote the mistake, and here it is found in the text. Offsets are UTF-16
// code units (JavaScript's own), as the macOS Accessibility API counts them.
import type { z } from "@hono/zod-openapi";
import type { Issue } from "@inmargin/contract";

export type IssueT = z.infer<typeof Issue>;
export type Found = Omit<IssueT, "start" | "end"> & { occurrence?: number };

/** Typographic quotes and dashes as plain ones (one UTF-16 unit for one, so offsets don't move): macOS turns ' into ’
 * as you type, and models quote with the plain one. */
export const plain = (s: string) => s.replace(/[‘’ʼ′]/g, "'").replace(/[“”″]/g, '"').replace(/[‐‑–—]/g, "-").replace(/\u00a0/g, " ");

const WORD = /[\p{L}\p{N}'’]/u;

/** The nth (1-based) occurrence of `needle` as words of their own (a quoted "i" is the word "i", not the one in
 * "This"): exact first, then ignoring case and quote styles; then anywhere, when it never stands alone. -1 when it is
 * not there. */
function nth(text: string, needle: string, n: number, anywhere = true): number {
  const passes: [string, string][] = [[text, needle], [plain(text).toLowerCase(), plain(needle).toLowerCase()]];
  const standalone = (hay: string, at: number, len: number) =>
    !(WORD.test(needle[0] ?? "") && WORD.test(hay[at - 1] ?? "")) && !(WORD.test(needle.at(-1) ?? "") && WORD.test(hay[at + len] ?? ""));
  for (const whole of anywhere ? [true, false] : [true]) {
    for (const [hay, ndl] of passes) {
      let seen = 0;
      for (let at = hay.indexOf(ndl); at >= 0; at = hay.indexOf(ndl, at + 1)) {
        if (whole && !standalone(hay, at, ndl.length)) continue;
        if (++seen === Math.max(1, n)) return at;
      }
    }
  }
  return -1;
}

/** A mistake of grammar, prepositions, spelling… is a few words; a model that quotes a whole sentence for one has
 * merged several, and the same mistake would never look the same twice. Tone and clarity may span a sentence. */
const MAX_WORDS = 6;
const LABELS = new Set(["error", "suggestion", "grammar", "preposition", "article", "verb_tense", "word_choice", "collocation",
  "word_order", "false_friend", "spelling", "punctuation", "tone", "clarity", "other"]);
const WIDE = new Set(["tone", "clarity"]);

/** Places each issue in the text; drops those whose quote isn't there, that change nothing, that are too wide for
 * their kind, that `keep` refuses (it may change the fix), or that overlap one before. The same mistake told twice is its
 * next place (models lose count), and a misspelled word is marked wherever it is, told or not. */
export function locate(text: string, found: Found[], keep: (i: IssueT) => IssueT | null = (i) => i): IssueT[] {
  const out: IssueT[] = [], again: Found[] = [];
  for (const f of found) {
    const original = f.original.trim();
    if (!original || plain(original) === plain(f.fix.trim())) continue;
    // Small models sometimes put another field's value in `fix` ("error", "spelling"): not a fix.
    if (LABELS.has(f.fix.trim().toLowerCase())) continue;
    if (!WIDE.has(f.category) && original.split(/\s+/).length > MAX_WORDS) continue;
    const { occurrence, ...rest } = f;
    const place = (n: number, anywhere: boolean) => {
      const start = nth(text, original, n, anywhere), end = start + original.length;
      if (start < 0) return "none";
      const twin = out.some((o) => o.start === start && o.end === end);
      if (twin || out.some((o) => start < o.end && end > o.start)) return twin ? "twin" : "taken";
      const kept = keep({ ...rest, original: text.slice(start, end), start, end });
      if (kept) out.push(kept);
      return "placed";
    };
    let n = occurrence ?? 1;
    for (let r = place(n, true); r === "twin"; r = place(++n, false));
    if (f.category === "spelling") again.push({ ...f, original });
  }
  for (const { occurrence: _, ...f } of again) {
    for (let n = 1, start; (start = nth(text, f.original, n, false)) >= 0; n++) {
      const end = start + f.original.length;
      // As written: another case may want another fix.
      if (text.slice(start, end) !== f.original || out.some((o) => start! < o.end && end > o.start)) continue;
      const kept = keep({ ...f, start, end });
      if (kept) out.push(kept);
    }
  }
  return out.sort((a, b) => a.start - b.start);
}

/** The pattern a mistake belongs to: the same mistake in any sample has the same key, whatever category a model gave it
 * this time (they label the same "I'm agree" grammar one day, verb tense the next). Quotes as plain ones. */
/** A spelling slip is about the misspelled word, whatever span the model quoted around it: "on porpuse → on purpose"
 * and "porpuse → purpose" are the same mistake. The words both sides share are dropped. Other kinds keep their span:
 * in "depend of → depend on" the verb is the point. */
export function core(i: Pick<IssueT, "original" | "fix"> & { category?: string }): { original: string; fix: string } {
  if (i.category !== "spelling") return { original: i.original, fix: i.fix };
  const a = i.original.trim().split(/\s+/), b = i.fix.trim().split(/\s+/);
  const same = (x?: string, y?: string) => x !== undefined && y !== undefined && plain(x).toLowerCase() === plain(y).toLowerCase();
  let p = 0; while (p < a.length - 1 && p < b.length - 1 && same(a[p], b[p])) p++;
  let q = 0; while (q < a.length - p - 1 && q < b.length - p - 1 && same(a[a.length - 1 - q], b[b.length - 1 - q])) q++;
  return { original: a.slice(p, a.length - q).join(" "), fix: b.slice(p, b.length - q).join(" ") };
}

export const patternKey = (i: Pick<IssueT, "original" | "fix"> & { category?: string }) => {
  const norm = (s: string) => plain(s).trim().toLowerCase().replace(/\s+/g, " ");
  const c = core(i);
  return `${norm(c.original)}→${norm(c.fix)}`;
};

/** The sentence around [start, end). */
export function sentenceAt(text: string, start: number, end: number): string {
  const before = text.slice(0, start);
  const from = Math.max(before.lastIndexOf(". "), before.lastIndexOf("? "), before.lastIndexOf("! "), before.lastIndexOf("\n"));
  const after = text.slice(end).search(/[.?!](\s|$)|\n/);
  const to = after < 0 ? text.length : end + after + 1;
  return text.slice(from < 0 ? 0 : from + 1, to).trim();
}

export const words = (text: string) => (text.match(/[\p{L}\p{N}'’-]+/gu) ?? []).length;
