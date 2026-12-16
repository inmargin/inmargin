// Issues as plain text, for a terminal or an agent.
import type { components } from "./schema";

type Issue = components["schemas"]["Issue"] & { action?: string };

/** The text with each issue marked in place: "It will [depend of → depend on] the review." */
export function marked(text: string, issues: Pick<Issue, "start" | "end" | "fix">[]): string {
  let out = text;
  for (const i of [...issues].sort((a, b) => b.start - a.start)) {
    if (i.start < 0 || i.end > out.length || i.start > i.end) continue;
    out = `${out.slice(0, i.start)}[${out.slice(i.start, i.end)} → ${i.fix}]${out.slice(i.end)}`;
  }
  return out;
}

const ACTION: Record<string, string> = { none: "", revealed: ", answer shown", accepted: ", fix applied", dismissed: ", ignored" };

/** One issue on a line: what was written, the fix, its kind, what the writer did with it, and why. */
export const issueText = (i: Issue): string =>
  `"${i.original}" → "${i.fix}" (${i.category.replace("_", " ")}, ${i.severity}${ACTION[i.action ?? "none"] ?? ""}): ${i.explanation || i.hint}`;
