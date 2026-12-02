// How an issue becomes a row of the memory, for the api (issues sent by a client) and the worker (issues it found):
// one place for the offset rule and the row's fields, so both write the same thing.
import { patternKey, type IssueT } from "./locate";

export type Action = "none" | "revealed" | "accepted" | "dismissed";
export type IssueIn = IssueT & { action?: Action | null };
export type Sample = { workspaceId: string; id: string; text: string; capturedAt: Date; language: string | null };

/** An issue's offsets (UTF-16 code units) point at what it says is there: its original or, once accepted, its fix
 * (applied, it is in the text now). A client's bug must not poison the memory. */
export const pointsAt = (text: string, i: IssueIn) =>
  Number.isInteger(i.start) && Number.isInteger(i.end) && i.start >= 0 && i.end > i.start && i.end <= text.length &&
  text.slice(i.start, i.end) === (i.action === "accepted" ? i.fix : i.original);

/** The rows for a sample's issues, dropping those that don't point at their words. */
export function issueRecords(s: Sample, issues: IssueIn[]) {
  return issues.filter((i) => pointsAt(s.text, i)).map((i) => ({
    workspaceId: s.workspaceId, sampleId: s.id, start: i.start, end: i.end, original: i.original, fix: i.fix, category: i.category,
    severity: i.severity, hint: i.hint, explanation: i.explanation, action: i.action ?? "none", patternKey: patternKey(i),
    capturedAt: s.capturedAt, language: s.language,
  }));
}

/** A language tag as kept: ISO 639-1, lower case ("pt-BR" → "pt"). */
export const baseLanguage = (tag: string | null | undefined) => tag?.toLowerCase().split(/[-_]/)[0] || null;
