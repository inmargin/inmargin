// What was written, newest first: each text as it was sent, its issues underlined in their pencil, and the notes in
// the margin beside it (what it should be, why, and what was done with it then).
import type { Sample, SampleIssue } from "@inmargin/sdk";
import { Fragment, useEffect, useState } from "react";
import { api } from "./api";
import { ACTION, appName, CATEGORY, day, Diff, group, time } from "./kinds";
import { navigate } from "./router";

export function Writing({ lang, q, to }: { lang?: string; q: string; to: (p: string) => string }) {
  const [items, setItems] = useState<Sample[] | null>(null);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState(q);

  const load = (cursor?: string) => {
    setNext(null); // a second click must not ask for the same page
    return api.samples.list({ language: lang, q: q || undefined, limit: 30, cursor }).then((r) => {
      setItems((old) => (cursor ? [...(old ?? []), ...r.items] : r.items));
      setNext(r.next);
    }, (e: Error) => { setError(e.message); setNext(cursor ?? null); });
  };
  useEffect(() => { setItems(null); setQuery(q); load(); }, [lang, q]);

  const forget = async (s: Sample) => {
    if (!confirm("Forget this text? Its mistakes leave your patterns too.")) return;
    await api.samples.delete(s.id).then(() => setItems((old) => old?.filter((x) => x.id !== s.id) ?? null), (e: Error) => setError(e.message));
  };

  const byDay: [string, Sample[]][] = [];
  for (const s of items ?? []) {
    const d = day(s.captured_at);
    if (byDay.at(-1)?.[0] === d) byDay.at(-1)![1].push(s); else byDay.push([d, [s]]);
  }

  return (
    <article className="writing">
      <form className="search" role="search" onSubmit={(e) => { e.preventDefault(); navigate(to(query.trim() ? `/writing?q=${encodeURIComponent(query.trim())}` : "/writing")); }}>
        <input type="search" placeholder="Find words you wrote" aria-label="Find words you wrote" value={query} onChange={(e) => setQuery(e.target.value)} />
      </form>
      {error && <p className="error">{error}</p>}
      {!items ? <p className="muted loading">Loading…</p>
        : !items.length ? <p className="muted">{q ? `Nothing with “${q}”.` : "Nothing written yet. What you send from your Mac shows up here."}</p>
        : byDay.map(([d, list]) => (
          <section key={d}>
            <h2 className="day">{d}</h2>
            {list.map((s) => <Entry key={s.id} s={s} onForget={() => forget(s)} />)}
          </section>
        ))}
      {next && <button className="more" onClick={() => load(next)}>Show older</button>}
    </article>
  );
}

function Entry({ s, onForget }: { s: Sample; onForget: () => void }) {
  const [hover, setHover] = useState<number | null>(null);
  const issues = s.issues.slice().sort((a, b) => a.start - b.start);
  return (
    <div className="entry">
      <div className="page">
        <p className="text"><Marked text={s.text} issues={issues} hover={hover} setHover={setHover} /></p>
        <p className="meta">
          {time(s.captured_at)}{appName(s.app) ? ` in ${appName(s.app)}` : ""}{s.source === "rewrite" ? ", a rewrite" : ""}
          {!s.checked && ", not checked yet"}
          <button className="quiet forget" onClick={onForget}>Forget</button>
        </p>
      </div>
      <ol className="margin" aria-label="Notes">
        {s.checked && !issues.length && <li className="clean">Nothing to change.</li>}
        {issues.map((i, n) => (
          <li key={n} className={`note ${group(i.category, i.severity)}${hover === n ? " hovered" : ""}`} onMouseEnter={() => setHover(n)} onMouseLeave={() => setHover(null)}>
            <span className="kind">{CATEGORY[i.category]}{i.severity === "suggestion" ? ", could read better" : ""}{ACTION[i.action ?? "none"] ? <span className={`action ${i.action}`}>{ACTION[i.action ?? "none"]}</span> : null}</span>
            <span className="fix"><Diff from={i.original} to={i.fix} /></span>
            {i.explanation && <span className="why">{i.explanation}</span>}
          </li>
        ))}
      </ol>
    </div>
  );
}

/** The text with each issue's words underlined. Offsets are UTF-16 code units, as JavaScript strings count. */
export function Marked({ text, issues, hover, setHover }: { text: string; issues: SampleIssue[]; hover?: number | null; setHover?: (n: number | null) => void }) {
  const out = [];
  let at = 0;
  issues.forEach((i, n) => {
    if (i.start < at || i.end > text.length) return;
    out.push(<Fragment key={`t${n}`}>{text.slice(at, i.start)}</Fragment>);
    // An applied fix: the text holds the fix, not what was written.
    out.push(
      <mark key={n} className={`${group(i.category, i.severity)}${hover === n ? " hovered" : ""}${i.action === "accepted" ? " applied" : ""}`}
        onMouseEnter={() => setHover?.(n)} onMouseLeave={() => setHover?.(null)}>
        {text.slice(i.start, i.end) || " "}
      </mark>,
    );
    at = i.end;
  });
  out.push(<Fragment key="end">{text.slice(at)}</Fragment>);
  return <>{out}</>;
}
