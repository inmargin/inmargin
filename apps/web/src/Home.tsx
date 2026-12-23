// The home: the mistake that came back most, with the person's own sentences and the answer one click away; whether it
// is getting better, week by week; what hasn't been seen for a month; the latest texts. Nothing written yet: a place to
// try it.
import type { Pattern, Sample, Schemas } from "@inmargin/sdk";
import { Diff } from "@inmargin/ui";
import { useState } from "react";
import { api } from "./api";
import { Around } from "./Mistakes";
import { categoryName, More, REPEATED, useLoad, when } from "./kinds";
import { link } from "./router";
import { useT } from "./i18n";
import { Try } from "./Try";

const DAY = 86_400_000, WEEKS = 12;
type Week = { from: string; words: number; rate: number };
type Top = { pattern: Pattern; week: boolean; times: Schemas["IssueOccurrence"][] };
type Data = { written: boolean; top: Top | null; weeks: Week[]; gone: Pattern[]; recent: Sample[] };

async function load(lang?: string): Promise<Data> {
  const now = Date.now(), iso = (days: number) => new Date(now - days * DAY).toISOString(), language = lang;
  const [recent, week, quarter, all, ...stats] = await Promise.all([
    api.samples.list({ language, limit: 3 }),
    api.patterns.list({ language, from: iso(7), limit: 1, ...REPEATED }),
    api.patterns.list({ language, from: iso(90), limit: 1, ...REPEATED }),
    api.patterns.list({ language, limit: 200, ...REPEATED }),
    ...Array.from({ length: WEEKS }, (_, i) => api.stats({ language, from: iso((WEEKS - i) * 7), to: iso((WEEKS - i - 1) * 7) })),
  ]);
  const pattern = week.items[0] ?? quarter.items[0];
  const top = pattern ? { pattern, week: !!week.items[0], times: (await api.issues.list({ pattern: pattern.key, language, limit: 3 })).items } : null;
  return {
    written: recent.items.length > 0 || stats.some((s) => s.samples > 0), top, recent: recent.items,
    weeks: stats.map((s, i) => ({ from: iso((WEEKS - i) * 7), words: s.words, rate: s.issues_per_100_words })),
    gone: all.items.filter((p) => new Date(p.last_seen).getTime() < now - 30 * DAY).sort((a, b) => b.last_seen.localeCompare(a.last_seen)).slice(0, 5),
  };
}

export function Home({ lang, to }: { lang?: string; to: (p: string) => string }) {
  const tr = useT(), { t } = tr;
  const { data, error } = useLoad(() => load(lang), `home ${lang ?? ""}`);
  if (error) return <p className="error" role="alert">{error}</p>;
  if (!data) return <p className="t2 loading">{t("loading")}</p>;
  if (!data.written && !lang) return <Try />;
  return (
    <article className="home">
      {data.top ? <TopMistake key={data.top.pattern.key} top={data.top} to={to} /> : <section><h1>{t("p_top_recent")}</h1><p className="t2">{t("p_top_none")}</p></section>}
      <div className="duo">
        <Rate weeks={data.weeks} />
        <section>
          <h2>{t("p_gone")}</h2>
          {data.gone.length ? <ul className="gone">{data.gone.map((p) => <li key={p.key + p.language}><a {...link(to(`/mistakes/${encodeURIComponent(p.key)}`))}><Diff from={p.original} to={p.fix} /></a><span className="t2 sm">{t("p_last", { day: tr.short(p.last_seen) })}</span></li>)}</ul>
            : <p className="t2 sm">{t("p_gone_none")}</p>}
        </section>
      </div>
      {data.recent.length > 0 && <section>
        <h2>{t("p_recent")}</h2>
        <ul className="recent">{data.recent.map((s) => <li key={s.id}><p className="wrote">{s.text}</p><span className="t2 sm">{tr.day(s.captured_at)}, {when(tr, s.captured_at, s.app)}</span></li>)}</ul>
        <More to={to("/writing")}>{t("p_all_writing")}</More>
      </section>}
    </article>
  );
}

function TopMistake({ top: { pattern: p, week, times }, to }: { top: Top; to: (p: string) => string }) {
  const tr = useT(), { t } = tr, [shown, show] = useState(false);
  const first = times[0];
  return (
    <section className="top">
      <h1>{t(week ? "p_top" : "p_top_recent")}</h1>
      <div className="note-card">
        <div className="margin" aria-live="polite">
          <span>{shown ? first?.explanation ?? categoryName(tr, p.category) : first?.hint ?? categoryName(tr, p.category)}</span>
          {shown ? <a {...link(to(`/mistakes/${encodeURIComponent(p.key)}`))}>{t("p_every")} ({tr.int(p.count)})</a> : <button onClick={() => show(true)}>{t("p_show")}</button>}
        </div>
        <ul className="page">
          {times.map((i) => <li key={i.id}><p className="wrote"><Around i={i} fix={shown} /></p><span className="t2 sm">{tr.day(i.captured_at)}, {when(tr, i.captured_at, i.app)}</span></li>)}
        </ul>
      </div>
    </section>
  );
}

function Rate({ weeks }: { weeks: Week[] }) {
  const { t, decimal, short } = useT();
  const wrote = weeks.filter((w) => w.words > 0), top = Math.max(...wrote.map((w) => w.rate), 0.1), last = wrote.at(-1);
  const from = weeks.findIndex((w) => w.words > 0), seen = weeks.slice(Math.max(0, from));
  const says = wrote.length > 1 ? t("p_rate_weeks", { n: seen.length, from: decimal(wrote[0]!.rate), to: decimal(last!.rate) }) : t("p_rate_one", { now: decimal(last?.rate ?? 0) });
  return (
    <section className="rate">
      <h2>{t("p_rate")}</h2>
      {!last ? <p className="t2 sm">{t("p_nothing")}</p> : <>
        <div className="bars" role="img" aria-label={says}>
          {seen.map((w) => <i key={w.from} className={w === last ? "last" : w.words ? "" : "none"} style={{ height: `${w.words ? Math.max(3, (w.rate / top) * 100) : 0}%` }}
            title={w.words ? t("p_week", { day: short(w.from), rate: decimal(w.rate) }) : t("p_week_none", { day: short(w.from) })} />)}
        </div>
        <p className="t2 sm trend">{says}</p>
      </>}
    </section>
  );
}
