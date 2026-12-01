// Words for categories, the four pencils (as on the Mac: red correctness, blue word choice, green clarity, purple
// tone, amber for "could read better"), and the small formatting helpers every page uses.
import type { ReactNode } from "react";

export const CATEGORY: Record<string, string> = {
  grammar: "Grammar", preposition: "Preposition", article: "Article", verb_tense: "Verb tense", word_choice: "Word choice",
  collocation: "Collocation", word_order: "Word order", false_friend: "False friend", spelling: "Spelling",
  punctuation: "Punctuation", tone: "Tone", clarity: "Clarity", other: "Other",
};
const GROUP: Record<string, string> = {
  grammar: "correctness", preposition: "correctness", article: "correctness", verb_tense: "correctness", word_order: "correctness",
  spelling: "correctness", punctuation: "correctness",
  word_choice: "words", collocation: "words", false_friend: "words",
  clarity: "clarity", other: "clarity", tone: "tone",
};
export const GROUPS = ["correctness", "words", "clarity", "tone"] as const;
export const GROUP_NAME: Record<string, string> = { correctness: "Correctness", words: "Word choice", clarity: "Clarity", tone: "Tone", soft: "Could read better" };
/** What colors an issue: its kind, or amber for a suggestion (nothing wrong, could read better). */
export const group = (category: string, severity?: string) => (severity === "suggestion" ? "soft" : GROUP[category] ?? "clarity");
export const groupOf = (category: string) => GROUP[category] ?? "clarity";

export const ACTION: Record<string, string> = { revealed: "answer shown", accepted: "fixed", dismissed: "ignored" };

/** "depend of" → "depend on": one word changed reads inline (depend ~~of~~ on); more, the whole phrase struck, then the fix. */
export function Diff({ from, to }: { from: string; to: string }): ReactNode {
  const x = from.split(/(\s+)/), y = to.split(/(\s+)/);
  let p = 0; while (p < x.length && p < y.length && x[p] === y[p]) p++;
  let s = 0; while (s < x.length - p && s < y.length - p && x[x.length - 1 - s] === y[y.length - 1 - s]) s++;
  const gone = x.slice(p, x.length - s).join(""), came = y.slice(p, y.length - s).join("");
  const words = (t: string) => t.trim().split(/\s+/).filter(Boolean).length;
  if (words(gone) > 1 || words(came) > 1 || (gone.trim() && came.trim() && p === 0)) {
    return <span className="diff"><del>{from}</del> <span className="arrow">→</span> <ins>{to}</ins></span>;
  }
  return (
    <span className="diff">
      {x.slice(0, p).join("")}
      {gone.trim() && <>{lead(gone)}<del>{gone.trim()}</del>{trail(gone)}</>}
      {gone.trim() && came.trim() ? " " : ""}
      {came.trim() && <>{lead(came)}<ins>{came.trim()}</ins>{trail(came)}</>}
      {x.slice(x.length - s).join("")}
    </span>
  );
}

/** The spaces around a changed word stay outside its strike-through: "~~a~~ time", not "~~a ~~time". */
const lead = (t: string) => t.match(/^\s*/)![0];
const trail = (t: string) => t.match(/\s*$/)![0];

const names = new Intl.DisplayNames(["en"], { type: "language" });
export const languageName = (code: string | null | undefined) => {
  if (!code || code === "und") return "Unknown";
  try { return names.of(code) ?? code; } catch { return code; }
};

const APPS: Record<string, string> = {
  "com.tinyspeck.slackmacgap": "Slack", "com.apple.mail": "Mail", "com.google.Chrome": "Chrome", "com.apple.Safari": "Safari",
  "com.apple.MobileSMS": "Messages", "com.apple.Notes": "Notes", "com.microsoft.teams2": "Teams", "com.microsoft.Outlook": "Outlook",
  "notion.id": "Notion", "com.linear": "Linear", "com.hnc.Discord": "Discord", "org.mozilla.firefox": "Firefox", "company.thebrowser.Browser": "Arc",
  "dev.inmargin.lab": "Lab",
};
/** A bundle id as a person names the app: com.tinyspeck.slackmacgap → Slack; unknown ids by their last part. */
export const appName = (app: string | null | undefined) => (app ? APPS[app] ?? app.split(".").pop()!.replace(/^./, (c) => c.toUpperCase()) : null);

export const int = (n: number) => n.toLocaleString("en");
export const day = (iso: string) => {
  const d = new Date(iso), today = new Date();
  const days = Math.round((new Date(today.toDateString()).getTime() - new Date(d.toDateString()).getTime()) / 86_400_000);
  if (days === 0) return "Today";
  if (days === 1) return "Yesterday";
  return d.toLocaleDateString("en", { weekday: days < 7 ? "long" : undefined, month: "long", day: "numeric", year: d.getFullYear() === today.getFullYear() ? undefined : "numeric" });
};
export const time = (iso: string) => new Date(iso).toLocaleTimeString("en", { hour: "numeric", minute: "2-digit" });
