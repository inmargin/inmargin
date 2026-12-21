// Mistakes grouped by what was written and its fix, most frequent first; and one of them, each time it was made.
import type { Schemas } from "@inmargin/sdk";
import { Diff } from "@inmargin/ui";
import { useState } from "react";
import { api } from "./api";
import { useT } from "./i18n";
import { ACTION, categoryName, REPEATED, useLoad, usePages, when } from "./kinds";
import { link } from "./router";

export function Mistakes({ lang, to }: { lang?: string; to: (p: string) => string }) {
  const tr = useT(), { t } = tr;
  const [only, setOnly] = useState<string | null>(null), [repeated, setRepeated] = useState(false);
  const { data, error } = useLoad(() => api.patterns.list({ language: lang, limit: 200, ...(repeated ? REPEATED : {}) }), `${lang ?? ""} ${repeated}`);
  const kinds = [...new Set(data?.items.map((p) => p.category))], pick = only && kinds.includes(only as never) ? only : null;
  const shown = data?.items.filter((p) => !pick || p.category === pick);
  return (
    <article className="mistakes">
      <h1>{t("p_mistakes")}</h1>
      <div className="filters">
        {kinds.length > 1 && <div className="seg">{[null, ...kinds].map((k) => <button key={k ?? "all"} aria-pressed={pick === k} onClick={() => setOnly(k)}>{k ? categoryName(tr, k) : t("p_all_kinds")}</button>)}</div>}
        <label className="check"><input type="checkbox" className="switch" checked={repeated} onChange={(e) => setRepeated(e.target.checked)} /> {t("p_only_repeated")}</label>
      </div>
      {error && <p className="error" role="alert">{error}</p>}
      {!shown ? !error && <p className="t2 loading">{t("loading")}</p> : !shown.length ? <p className="t2">{t("p_no_mistakes")}</p>
        : <ol className="group patterns">{shown.map((p) => (
          <li key={p.key + p.language} className="pattern"><a {...link(to(`/mistakes/${encodeURIComponent(p.key)}`))}>
            <span className="times">{tr.int(p.count)}×</span><span className="what"><Diff from={p.original} to={p.fix} />{p.examples[0] && <span className="example t2">{p.examples[0]}</span>}</span>
            <span className="t2 sm">{categoryName(tr, p.category)}</span></a></li>
        ))}</ol>}
    </article>
  );
}

export function Pattern({ patternKey, lang, to }: { patternKey: string; lang?: string; to: (p: string) => string }) {
  const tr = useT(), { t } = tr;
  const { items, next, error, more } = usePages((cursor) => api.issues.list({ pattern: patternKey, language: lang, limit: 50, cursor }), `${patternKey} ${lang ?? ""}`);
  const first = items?.[0];
  return (
    <article className="one">
      <a className="back t2" {...link(to("/mistakes"))}>← {t("p_mistakes")}</a>
      {error && <p className="error" role="alert">{error}</p>}
      {!items ? <p className="t2 loading">{t("loading")}</p> : !first ? <p className="t2">{t("p_not_yours")}</p> : <>
        <h1><Diff from={first.original} to={first.fix} /></h1>
        <p className="trend">{first.explanation} <span className="t2">{categoryName(tr, first.category)}, {next ? `${tr.int(items.length)}+ ×` : tr.tn("p_times", items.length)}.</span></p>
        <ol className="group occurrences">{items.map((i) => (
          <li key={i.id}><p className="wrote"><Around i={i} /></p><p className="t2 sm">{tr.day(i.captured_at)}, {when(tr, i.captured_at, i.app)}{ACTION[i.action ?? ""] && `, ${t(ACTION[i.action ?? ""]!)}`}</p></li>
        ))}</ol>
        {next && <button className="btn" onClick={more}>{t("p_more")}</button>}
      </>}
    </article>
  );
}

/** The sentence with the words underlined where they are (ignoring case and typographic quotes), or with their fix. */
export function Around({ i, fix }: { i: Schemas["IssueOccurrence"]; fix?: boolean }) {
  const plain = (s: string) => s.toLowerCase().replace(/[’‘]/g, "'"), words = i.action === "accepted" ? i.fix : i.original;
  const at = plain(i.sentence).indexOf(plain(words));
  if (at < 0) return <>{i.sentence}</>;
  return <>{i.sentence.slice(0, at)}{fix ? <Diff from={i.original} to={i.fix} /> : <mark className={`u${i.severity === "suggestion" ? " soft" : ""}`}>{i.sentence.slice(at, at + words.length)}</mark>}{i.sentence.slice(at + words.length)}</>;
}
