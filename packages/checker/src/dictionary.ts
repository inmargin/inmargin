// The writer's dictionary: names and terms that are right as written. The whole list never reaches the model: only the
// terms in the text at hand do (so it can grow at no cost), and what the model answers is held to them here, in code.
// apps/desktop/core/src/dictionary.rs does the same for the system's spell checker: change both.
import { plain, type IssueT } from "./locate";

const INSIDE = "[\\p{L}\\p{M}\\p{N}]";
const finder = (term: string) => new RegExp(`(?<!${INSIDE})${plain(term).replace(/[.*+?^${}()|[\]\\/]/g, "\\$&")}(?!${INSIDE})`, "giu");

/** A term as it is kept: one line, single spaces. */
export const cleanTerm = (term: string) => term.normalize("NFC").trim().replace(/\s+/g, " ");
/** The same term whatever its capitals and quotes. */
export const termKey = (term: string) => plain(cleanTerm(term)).toLowerCase();

/** Each time `term` stands in the text as words of its own, whatever its capitals: as it is written there. */
const forms = (text: string, term: string) =>
  [...plain(text).matchAll(finder(term))].map((m) => text.slice(m.index, m.index + m[0].length));

/** The terms of the dictionary that are in this text. */
export function termsIn(text: string, dictionary: string[]): string[] {
  const lower = plain(text).toLowerCase();
  return dictionary.filter((t) => lower.includes(plain(t).toLowerCase()) && forms(text, t).length > 0);
}

/** `out` with each term written as it is in `source` ("Hompp" back to "hompp"). */
function asWritten(out: string, source: string, terms: string[]): string {
  for (const t of terms) {
    const written = forms(source, t);
    if (!written.length) continue;
    let at = 0, next = "";
    for (const m of plain(out).matchAll(finder(t))) {
      const end = m.index + m[0].length, is = out.slice(m.index, end);
      next += out.slice(at, m.index) + (written.includes(is) ? is : written[0]);
      at = end;
    }
    out = next + out.slice(at);
  }
  return out;
}

/** An issue that leaves the terms alone, or null when its fix changes one. "hompp depend of" → "Hompp depend on" stays,
 * as "hompp depend on". */
export function sparing(text: string, i: IssueT, terms: string[]): IssueT | null {
  const fix = asWritten(i.fix, i.original, terms);
  if (plain(fix) === plain(i.original)) return null;
  const after = text.slice(0, i.start) + fix + text.slice(i.end);
  const count = (all: string[], f: string) => all.filter((x) => x === f).length;
  const changes = terms.some((t) => {
    const was = forms(text, t), is = forms(after, t);
    return was.some((f) => count(is, f) < count(was, f));
  });
  return changes ? null : { ...i, fix };
}

/** A new version of the text with its terms as written, and the terms it lost altogether. */
export function keepTerms(version: string, text: string, terms: string[]) {
  const kept = asWritten(version, text, terms);
  return { text: kept, lost: terms.filter((t) => !forms(kept, t).length) };
}
