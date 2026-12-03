// Mistakes grouped by what was written and its fix, most frequent first; and one of them, each time it was made.
import type { Pattern as P, Schemas } from "@inmargin/sdk";
import { useEffect, useState } from "react";
import { api } from "./api";
import { ACTION, appName, CATEGORY, day, Diff, GROUP_NAME, GROUPS, groupOf, languageName, time } from "./kinds";
import { PatternRow } from "./Overview";
import { link } from "./router";

export function Mistakes({ lang, to }: { lang?: string; to: (p: string) => string }) {
  const [items, setItems] = useState<P[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [only, setOnly] = useState<string | null>(null);
  const [repeated, setRepeated] = useState(false);
  useEffect(() => {
    setItems(null);
    api.patterns.list({ language: lang, limit: 200, min_count: repeated ? 2 : 1 }).then((r) => setItems(r.items), (e: Error) => setError(e.message));
  }, [lang, repeated]);
  const shown = (items ?? []).filter((p) => !only || groupOf(p.category) === only);

  return (
    <article className="mistakes">
      <h1>Mistakes</h1>
      <div className="filters">
        <div className="chips" role="group" aria-label="Kind">
          {[null, ...GROUPS].map((g) => (
            <button key={g ?? "all"} className={`chip ${g ?? ""}${only === g ? " on" : ""}`} aria-pressed={only === g} onClick={() => setOnly(g)}>
              {g && <i />}{g ? GROUP_NAME[g] : "All kinds"}
            </button>
          ))}
        </div>
        <label className="check"><input type="checkbox" checked={repeated} onChange={(e) => setRepeated(e.target.checked)} /> Only the ones made more than once</label>
      </div>
      {error && <p className="error">{error}</p>}
      {!items ? <p className="muted loading">Loading…</p>
        : !shown.length ? <p className="muted">No mistakes here{repeated ? " made more than once" : ""}.</p>
        : <ol className="patterns">{shown.map((p) => <PatternRow key={p.key + p.language} p={p} to={to} />)}</ol>}
    </article>
  );
}

export function Pattern({ patternKey, lang, to }: { patternKey: string; lang?: string; to: (p: string) => string }) {
  const [items, setItems] = useState<Schemas["IssueOccurrence"][] | null>(null);
  const [next, setNext] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = (cursor?: string) => {
    setNext(null); // a second click must not ask for the same page
    return api.issues.list({ pattern: patternKey, language: lang, limit: 50, cursor }).then((r) => {
      setItems((old) => (cursor ? [...(old ?? []), ...r.items] : r.items));
      setNext(r.next);
    }, (e: Error) => { setError(e.message); setNext(cursor ?? null); });
  };
  useEffect(() => { setItems(null); load(); }, [patternKey, lang]);

  const first = items?.[0];
  return (
    <article className="pattern-page">
      <a className="back" {...link(to("/mistakes"))}>Mistakes</a>
      {error && <p className="error">{error}</p>}
      {!items ? <p className="muted loading">Loading…</p> : !first ? <p className="muted">This mistake isn’t in your writing{lang ? ` in ${languageName(lang)}` : ""}.</p> : (
        <>
          <h1 className={`big ${groupOf(first.category)}`}><Diff from={first.original} to={first.fix} /></h1>
          <p className="trend">{CATEGORY[first.category]}, {items.length}{next ? "+" : ""} time{items.length === 1 ? "" : "s"}. {first.explanation}</p>
          <ol className="occurrences">
            {items.map((i) => (
              <li key={i.id}>
                <p className="text"><Around sentence={i.sentence} words={i.action === "accepted" ? i.fix : i.original} cls={groupOf(i.category)} /></p>
                <p className="meta">
                  {day(i.captured_at)}, {time(i.captured_at)}{appName(i.app) ? ` in ${appName(i.app)}` : ""}
                  {ACTION[i.action ?? "none"] && <span className={`action ${i.action}`}>{ACTION[i.action ?? "none"]}</span>}
                </p>
              </li>
            ))}
          </ol>
          {next && <button className="more" onClick={() => load(next)}>Show more</button>}
        </>
      )}
    </article>
  );
}

/** The sentence with the words underlined where they are (ignoring case and typographic quotes). */
function Around({ sentence, words, cls }: { sentence: string; words: string; cls: string }) {
  const plain = (s: string) => s.toLowerCase().replace(/[’‘]/g, "'");
  const at = plain(sentence).indexOf(plain(words));
  if (at < 0) return <>{sentence}</>;
  return <>{sentence.slice(0, at)}<mark className={cls}>{sentence.slice(at, at + words.length)}</mark>{sentence.slice(at + words.length)}</>;
}
