// The overview: the last 30 days in a sentence or two, how that compares with the 30 before, what kind of mistakes
// they are, and the ones that keep coming back.
import type { Pattern, Schemas } from "@inmargin/sdk";
import { useEffect, useState } from "react";
import { api } from "./api";
import { CATEGORY, Diff, GROUP_NAME, GROUPS, groupOf, int, languageName } from "./kinds";
import { link } from "./router";

type Stats = Schemas["Stats"];
const DAY = 86_400_000;

export function Overview({ lang, to }: { lang?: string; to: (p: string) => string }) {
  const [data, setData] = useState<{ now: Stats; before: Stats; ever: Stats; patterns: Pattern[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    setData(null);
    const now = Date.now(), iso = (t: number) => new Date(t).toISOString();
    Promise.all([
      api.stats({ language: lang, from: iso(now - 30 * DAY) }),
      api.stats({ language: lang, from: iso(now - 60 * DAY), to: iso(now - 30 * DAY) }),
      api.stats({ language: lang }),
      api.patterns.list({ language: lang, from: iso(now - 90 * DAY), limit: 8, min_count: 2 }),
    ]).then(([n, b, e, p]) => setData({ now: n, before: b, ever: e, patterns: p.items }), (e: Error) => setError(e.message));
  }, [lang]);

  if (error) return <p className="error">{error}</p>;
  if (!data) return <p className="muted loading">Loading…</p>;
  const { now, before, ever, patterns } = data;
  if (!ever.samples) return <Empty />;

  const rate = now.issues_per_100_words, was = before.issues_per_100_words;
  const where = lang ? ` in ${languageName(lang)}` : "";
  const groups = GROUPS.map((g) => ({ g, n: now.by_category.filter((c) => groupOf(c.category) === g).reduce((a, c) => a + c.count, 0) })).filter((x) => x.n);
  const total = groups.reduce((a, x) => a + x.n, 0);

  return (
    <article className="overview">
      <h1 className="lede">
        {now.samples
          ? <>In the last 30 days you wrote <b>{int(now.words)} word{now.words === 1 ? "" : "s"}</b>{where} across {int(now.samples)} message{now.samples === 1 ? "" : "s"}, with <b>{fmt(rate)} mistakes</b> every 100 words.</>
          : <>Nothing written{where} in the last 30 days. Before that, {int(ever.words)} words.</>}
      </h1>
      {now.samples > 0 && before.samples > 0 && (
        <p className="trend">
          {rate < was ? "Fewer" : rate > was ? "More" : "As many"} than the 30 days before ({fmt(was)} per 100 words).
        </p>
      )}

      {total > 0 && (
        <section>
          <h2>What kind</h2>
          <div className="bar" role="img" aria-label={groups.map((x) => `${GROUP_NAME[x.g]} ${x.n}`).join(", ")}>
            {groups.map((x) => <span key={x.g} className={`pencil ${x.g}`} style={{ flexGrow: x.n }} />)}
          </div>
          <ul className="legend">
            {groups.map((x) => (
              <li key={x.g} className={x.g}><i />{GROUP_NAME[x.g]} <span className="muted">{x.n}</span></li>
            ))}
          </ul>
          <p className="muted small">
            Most often: {now.by_category.slice().sort((a, b) => b.count - a.count).slice(0, 3).map((c) => CATEGORY[c.category]?.toLowerCase()).join(", ")}.
          </p>
        </section>
      )}

      {patterns.length > 0 && (
        <section>
          <h2>Keeps coming back</h2>
          <ol className="patterns">
            {patterns.map((p) => <PatternRow key={p.key + p.language} p={p} to={to} />)}
          </ol>
          <a className="more" {...link(to("/mistakes"))}>All mistakes</a>
        </section>
      )}

      {!lang && ever.by_language.length > 1 && (
        <section>
          <h2>By language</h2>
          <table className="langtable">
            <thead><tr><th>Language</th><th>Words</th><th>Mistakes per 100 words</th></tr></thead>
            <tbody>
              {ever.by_language.map((l) => (
                <tr key={l.language ?? "und"}>
                  <td>{l.language ? <a {...link(`/?lang=${l.language}`)}>{languageName(l.language)}</a> : languageName(l.language)}</td>
                  <td>{int(l.words)}</td>
                  <td>{l.words ? fmt((l.issues / l.words) * 100) : "–"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </section>
      )}
    </article>
  );
}

export function PatternRow({ p, to }: { p: Pattern; to: (p: string) => string }) {
  return (
    <li className={`pattern ${groupOf(p.category)}`}>
      <a {...link(to(`/mistakes/${encodeURIComponent(p.key)}`))}>
        <span className="count">{p.count}×</span>
        <span className="what"><Diff from={p.original} to={p.fix} /></span>
        <span className="muted small">{CATEGORY[p.category]}{p.revealed ? `, answer asked ${p.revealed}×` : ""}</span>
      </a>
      {p.examples[0] && <p className="example">{p.examples[0]}</p>}
    </li>
  );
}

const fmt = (n: number) => (Math.round(n * 10) / 10).toLocaleString("en");

function Empty() {
  return (
    <div className="empty">
      <h1 className="lede">Nothing here yet.</h1>
      <p>Write in Slack, Mail or any app on your Mac with InMargin running. What you send shows up here, with what was off in it.</p>
    </div>
  );
}
