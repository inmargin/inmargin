// What was written, newest first: each text as it was sent, what was off in it underlined, and the notes in the margin
// beside it (what it should be, why, and what was done with it then).
import type { Sample, Schemas } from "@inmargin/sdk";
import { Diff } from "@inmargin/ui";
import { Fragment, useState } from "react";
import { api } from "./api";
import { useT } from "./i18n";
import { ACTION, categoryName, soft, usePages, when } from "./kinds";
import { navigate } from "./router";

type Issue = Schemas["Issue"] & { action?: string };
type Hover = { hover: number | null; setHover: (n: number | null) => void };

export function Writing({ lang, q, to }: { lang?: string; q: string; to: (p: string) => string }) {
  const tr = useT(), { t } = tr;
  const { items, next, error, more, drop } = usePages((cursor) => api.samples.list({ language: lang, q: q || undefined, limit: 30, cursor }), `${lang ?? ""} ${q}`);
  const [failed, setFailed] = useState("");
  const forget = async (s: Sample) => {
    if (confirm(t("p_forget_sure"))) await api.samples.delete(s.id).then(() => drop((x) => x.id === s.id), (e: Error) => setFailed(e.message));
  };
  const days: [string, Sample[]][] = [];
  for (const s of items ?? []) {
    const d = tr.day(s.captured_at);
    if (days.at(-1)?.[0] === d) days.at(-1)![1].push(s); else days.push([d, [s]]);
  }
  return (
    <article className="writing">
      <h1>{t("p_writing")}</h1>
      <form className="search" role="search" onSubmit={(e) => { e.preventDefault(); const v = String(new FormData(e.currentTarget).get("q")).trim(); navigate(to(v ? `/writing?q=${encodeURIComponent(v)}` : "/writing")); }}>
        <input key={q} className="field" name="q" type="search" placeholder={t("p_find")} aria-label={t("p_find")} defaultValue={q} />
      </form>
      {(error || failed) && <p className="error" role="alert">{error || failed}</p>}
      {!items ? <p className="t2 loading">{t("loading")}</p>
        : !items.length ? !error && <p className="t2">{q ? t("p_find_none", { q }) : t("p_nothing")}</p>
        : days.map(([d, list]) => <section key={d}><h2 className="day">{d}</h2>{list.map((s) => <Entry key={s.id} s={s} onForget={() => forget(s)} />)}</section>)}
      {next && <button className="btn" onClick={more}>{t("p_older")}</button>}
    </article>
  );
}

function Entry({ s, onForget }: { s: Sample; onForget: () => void }) {
  const tr = useT(), { t } = tr, [hover, setHover] = useState<number | null>(null);
  const issues = s.issues.slice().sort((a, b) => a.start - b.start);
  return (
    <div className="entry">
      <div className="page">
        <p className="text wrote"><Marked text={s.text} issues={issues} hover={hover} setHover={setHover} /></p>
        <p className="meta t2 sm">{[when(tr, s.captured_at, s.app), s.source === "rewrite" && t("p_rewrite"), !s.checked && t("p_unchecked")].filter(Boolean).join(", ")} <button className="btn gh forget" onClick={onForget}>{t("p_forget")}</button></p>
      </div>
      <Notes issues={issues} checked={s.checked} hover={hover} setHover={setHover} />
    </div>
  );
}

export function Notes({ issues, checked, hover, setHover }: { issues: Issue[]; checked: boolean } & Hover) {
  const tr = useT(), { t } = tr;
  return (
    <ol className="notes" aria-label={t("p_notes")}>
      {checked && !issues.length && <li className="t2 sm">{t("p_clean")}</li>}
      {issues.map((i, n) => (
        <li key={n} className={`note${soft(i.severity)}${hover === n ? " on" : ""}`} onMouseEnter={() => setHover(n)} onMouseLeave={() => setHover(null)}>
          <span className="fix"><Diff from={i.original} to={i.fix} /></span>
          {i.explanation && <span className="why">{i.explanation}</span>}
          <span className="t2 sm">{[categoryName(tr, i.category), i.severity === "suggestion" && t("better").toLowerCase(), ACTION[i.action ?? ""] && t(ACTION[i.action ?? ""]!)].filter(Boolean).join(", ")}</span>
        </li>
      ))}
    </ol>
  );
}

/** The text with each issue's words underlined. Offsets are UTF-16 code units, as JavaScript strings count. */
export function Marked({ text, issues, hover, setHover }: { text: string; issues: Issue[] } & Hover) {
  const out: React.ReactNode[] = [];
  let at = 0;
  issues.forEach((i, n) => {
    if (i.start < at || i.end > text.length) return;
    out.push(<Fragment key={`t${n}`}>{text.slice(at, i.start)}</Fragment>);
    // An applied fix: the text holds the fix, not what was written.
    out.push(<mark key={n} className={`u${soft(i.severity)}${hover === n ? " on" : ""}${i.action === "accepted" ? " applied" : ""}`} onMouseEnter={() => setHover(n)} onMouseLeave={() => setHover(null)}>{text.slice(i.start, i.end) || " "}</mark>);
    at = i.end;
  });
  return <>{out}{text.slice(at)}</>;
}
