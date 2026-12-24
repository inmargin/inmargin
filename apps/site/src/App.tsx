// The landing page (inmargin.dev). The page's margin is Margo: in the first top she is a column whose note follows the
// sentence pointed at; in the second ("direct") she reads a chat message before it goes. Everything on it is an example
// anyone can press, none of it a real person's text.
import { detect, LOCALE_NAMES, LOCALES, TAGS, type Locale } from "@inmargin/i18n";
import { Diff, face, Logo, Margo, watchPointer, type Face } from "@inmargin/ui";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { CONTENT, type Content } from "./content";
import { DOWNLOAD, GITHUB, path, type Kind, type Page } from "./pages";
import { PRIVACY } from "./privacy";
import { useApp } from "./source";

const CHOSE = "inmargin_site_language";
const chose = () => { try { return !!localStorage.getItem(CHOSE); } catch { return false; } };
const remember = (l: Locale) => { try { localStorage.setItem(CHOSE, l); } catch { /* storage is off: it asks again next time */ } };

export function App({ locale, kind }: Page) {
  const c = CONTENT[locale];
  useEffect(() => watchPointer(), []);
  return <>
    <a className="skip" href="#main">{c.skip}</a>
    <Top c={c} locale={locale} kind={kind} />
    <main id="main">{kind === "privacy" ? <Privacy locale={locale} /> : <Landing c={c} locale={locale} direct={kind === "direct"} />}</main>
    <footer><span className="logo"><Logo /></span><a href={path(locale, "privacy")}>{c.nav[1]}</a><a href={GITHUB}>GitHub</a><a href="/llms.txt">llms.txt</a></footer>
  </>;
}

/** Who is signed in, asked of the identity provider once the page is up (the server renders the signed-out page). */
function useSession() {
  const [signed, set] = useState(false);
  useEffect(() => { fetch(`${__AUTH_URL__}/session`, { credentials: "include" }).then((r) => r.json()).then((j) => set(!!j.signed_in)).catch(() => {}); }, []);
  return signed;
}

function Top({ c, locale, kind }: { c: Content; locale: Locale; kind: Kind }) {
  const app = useApp(), signed = useSession(), [offer, setOffer] = useState<Locale | null>(null);
  // Offers the reader's language once; it never redirects.
  useEffect(() => { const l = detect(navigator.languages); if (locale === "en" && l !== "en" && !chose()) setOffer(l); }, [locale]);
  return <>
    {offer && <aside className="offer" lang={TAGS[offer]}>{CONTENT[offer].offer.text} <a href={path(offer, kind)} onClick={() => remember(offer)}>{CONTENT[offer].offer.go}</a><button aria-label="×" onClick={() => { remember("en"); setOffer(null); }}>×</button></aside>}
    <header className="bar"><a className="home" href={path(locale)} aria-label="InMargin"><Logo /></a>
      <a className="t" href={`${path(locale)}#does`}>{c.nav[0]}</a><a className="t" href={path(locale, "privacy")}>{c.nav[1]}</a>
      <nav className="seg" aria-label="Language">{LOCALES.map((l) => <a key={l} href={path(l, kind)} hrefLang={l} lang={TAGS[l]} title={LOCALE_NAMES[l]} aria-label={LOCALE_NAMES[l]} aria-current={l === locale ? "page" : undefined} onClick={() => remember(l)}>{l.toUpperCase()}</a>)}</nav>
      <a className="btn" href={app}>{signed ? c.open : c.nav[2]}</a></header>
  </>;
}

/** Windows visitors get the Windows installer first (the server renders the Mac's; the client switches). Umami, where it is on,
 * counts the clicks by what they are named here. */
function Downloads({ c }: { c: Content }) {
  const [win, set] = useState(false);
  useEffect(() => set(/Windows/.test(navigator.userAgent)), []);
  const both = [<a key="mac" className={`btn${win ? "" : " pri"}`} href={DOWNLOAD.mac} data-umami-event="download" data-umami-event-os="mac">{c.mac}</a>, <a key="win" className={`btn${win ? " pri" : ""}`} href={DOWNLOAD.win} data-umami-event="download" data-umami-event-os="windows">{c.win}</a>];
  return <div className="cta">{win ? both.reverse() : both}</div>;
}

function Landing({ c, locale, direct }: { c: Content; locale: Locale; direct: boolean }) {
  return <>
    {direct ? <Direct c={c} /> : <MarginTop c={c} />}
    <section className="b does" id="does"><h2>{c.does}</h2><p className="ld">{c.doesSub}</p><Cards c={c} locale={locale} /></section>
    <section className="b"><h2>{c.way}</h2><p className="ld">{c.waySub}</p><Ways c={c} /></section>
    <section className="b ink"><div className="two"><div><span className="new">{c.isNew}</span><h2>{c.talk.h}</h2><p className="ld">{c.talk.p}</p></div>
      <div className="ch" lang="en"><b className="who">Ana</b><div className="q">Can you send the notes by Wednesday?</div><div className="n"><Margo face="side" /><div><b>by Wednesday</b><span lang={TAGS[locale]}>{c.talk.note}</span></div></div><div className="e">Sure, I’ll send them <u className="u">on Thursday</u>.</div></div></div></section>
    <section className="b" id="privacy"><h2>{c.reads}</h2><div className="pv">{[c.does_, c.doesnt].map(([h, list]) => <div key={h}><h3>{h}</h3><ul>{list.map((x) => <li key={x}>{x}</li>)}</ul></div>)}</div><p className="all"><a href={path(locale, "privacy")}>{c.policy}</a></p></section>
    <section className="b ink"><div className="two"><div><h2>{c.openTo[0]}</h2><p className="ld">{c.openTo[1]}</p><p className="gh"><a className="btn" href={GITHUB}>GitHub</a></p></div>
      <pre><i>$</i> claude mcp add --transport http inmargin https://mcp.inmargin.dev/mcp{"\n\n"}<i>&gt;</i> {c.ask}{"\n"}<i>{c.answer}</i></pre></div></section>
    <section className="b end"><h2>{c.end[0]}</h2><p className="ld">{c.end[1]}</p><Downloads c={c} /><div className="crowd" aria-hidden="true">{(["good", "look", "wow", "side", "sleep"] as Face[]).map((f) => <Margo key={f} face={f} className={f} />)}</div></section>
  </>;
}

function MarginTop({ c }: { c: Content }) {
  const [on, set] = useState(0), slip = c.slips[on]!;
  const column = useRef<HTMLDivElement>(null), note = useRef<HTMLParagraphElement>(null), rows = useRef<HTMLDivElement>(null);
  // Her note stands beside the sentence it is about.
  const place = () => {
    const box = column.current, n = note.current, row = rows.current?.children[on];
    if (!box?.offsetHeight || !n || !row) return;
    const a = box.getBoundingClientRect(), b = row.getBoundingClientRect();
    n.style.top = `${Math.min(b.top + b.height / 2 - a.top, a.height - n.offsetHeight / 2 - 18)}px`;
  };
  useLayoutEffect(place, [on]);
  useEffect(() => { addEventListener("resize", place); document.fonts.ready.then(place); return () => removeEventListener("resize", place); }, [on]);
  return <section className="h"><div className="col"><div ref={column}><svg className="f margo" viewBox="14 38 72 80" aria-hidden="true" dangerouslySetInnerHTML={{ __html: face(slip[5]) }} /><p className="note" ref={note} role="status">{slip[4]}</p></div></div>
    <div className="r"><h1>{c.h}</h1><p className="ld">{c.lead}</p><Downloads c={c} /><p className="fr">{c.free}</p><div className="pk"><Margo face={slip[5]} /></div>
      <div className="rows" ref={rows}>{c.slips.map(([a, wrong, z, right, why], i) => (
        <button key={wrong} className={`s${i === on ? " on" : ""}`} aria-expanded={i === on} onClick={() => set(i)} onPointerEnter={(e) => e.pointerType === "mouse" && set(i)}>{a}{i === on ? <><del>{wrong}</del> <ins>{right}</ins></> : <u className="u">{wrong}</u>}{z}<small>{why}</small></button>))}</div></div></section>;
}

const CHATS: [string, string, string, string, string, string, Face][] = [["Ana", "Can we ship today?", "Maybe, it ", "depends of", " the last review.", "depends on", "found"], ["Leo", "Can you join us?", "Sure, see you ", "tomorow", " at three!", "tomorrow", "wow"], ["Ana", "The draft is ready!", "Great. ", "It is necessary that you review it", ", Leo.", "Could you please review it", "side"]];
function Direct({ c }: { c: Content }) {
  const [at, setAt] = useState(0), [typed, type] = useState(Infinity), [sent, send] = useState(false);
  const [who, asks, a, wrong, z, right, mood] = CHATS[at]!, full = a + wrong + z, done = typed >= full.length + 5;
  const play = (i: number) => { setAt(i); send(false); type(matchMedia("(prefers-reduced-motion: reduce)").matches ? Infinity : 0); };
  useEffect(() => { play(0); }, []);
  useEffect(() => { if (done) return; const t = setTimeout(() => type((n) => n + 1), 42); return () => clearTimeout(t); }, [typed, done]);
  return <section className="v2"><div><div><h1>{c.direct.h}</h1><p className="ld">{c.lead}</p><Downloads c={c} /><p className="fr">{c.free}</p><div className="tri" aria-hidden="true"><Margo face="good" /><Margo /><Margo face="cheer" /></div></div>
    <div className="bx"><div className="cv" lang="en"><b className="who">{who}</b><div className="q">{asks}</div>
      {sent && <div className="me">{a}<b>{right}</b>{z}</div>}
      {done && !sent && <div className="n" role="status"><Margo face={mood} /><div><b>{right}</b><span lang="">{c.direct.notes[at]}</span></div><button onClick={() => send(true)}>{c.fix}</button></div>}
      <div className="e">{sent ? <i className="cc" /> : done ? <>{a}<u className="u">{wrong}</u>{z}</> : <>{full.slice(0, typed)}<i className="cc" /></>}</div></div>
      <div className="tabs">{c.direct.tabs.map((x, i) => <button key={x} aria-pressed={i === at} onClick={() => play(i)}>{x}</button>)}</div></div></div></section>;
}

const VERSIONS = ["Could you take a look at this today?", "Would you be able to review this by the end of the day?", "Can you check this today?"];
const ELSEWHERE: [string, ReactNode][] = [["PT", <><del>Haviam</del> <ins>Havia</ins> três pessoas na fila.</>], ["EN", <>She <del>don’t</del> <ins>doesn’t</ins> know yet.</>], ["ES", <><del>Hubieron</del> <ins>Hubo</ins> muchas preguntas.</>], ["FR", <><del>J’ai allé</del> <ins>Je suis allé</ins> au bureau.</>]];
const CODES = ["pt", "en", "es", "fr"];
function Cards({ c, locale }: { c: Content; locale: Locale }) {
  const [fixed, fix] = useState(false), [tone, setTone] = useState(0), [lang, setLang] = useState(Math.max(0, CODES.indexOf(locale)));
  const title = (i: number) => <><h3>{c.cards[i]![0]}</h3><p>{c.cards[i]![1]}</p></>;
  return <div className="bt">
    <div className="k w pink">{title(0)}<Margo face={fixed ? "good" : "found"} /><div className="xp" lang="en">{fixed ? <>Can you send me <ins>the</ins> file <ins>tomorrow</ins>? We need <ins>to discuss it</ins>.</> : <>Can you send me <u className="u">teh</u> file <u className="u">tomorow</u>? We need <u className="u">discuss about it</u>.</>}</div><div className="row2"><button className="pl d" onClick={() => fix(!fixed)}>{fixed ? `↻ ${c.again}` : c.fixAll}</button></div></div>
    <div className="k w sky">{title(2)}<div className="xp" lang="en">{VERSIONS[tone]}</div><div className="row2">{c.tones.map((x, i) => <button key={x} className="pl" aria-pressed={i === tone} onClick={() => setTone(i)}>{x}</button>)}</div></div>
    <div className="k mint">{title(1)}<div className="xp" lang="en"><del>It is necessary that you review it.</del><br /><ins>Could you please review it?</ins></div></div>
    <div className="k sun">{title(3)}<div className="xp" lang={CODES[lang]}>{ELSEWHERE[lang]![1]}</div><div className="row2">{ELSEWHERE.map(([x], i) => <button key={x} className="pl" aria-pressed={i === lang} onClick={() => setLang(i)}>{x}</button>)}</div></div>
    <div className="k lilac">{title(4)}<div className="row2 down">{["Ana Souza", "Kubo", "Projeto Lua", "v2.1"].map((x) => <span key={x} className="pl">{x}</span>)}</div></div>
    <div className="k wide">{title(5)}<Margo face="side" /><div className="back"><span className="hg">13×</span><span className="dp" lang="en"><Diff from="depend of" to="depend on" /></span><span>{c.example}</span></div></div>
  </div>;
}

function Ways({ c }: { c: Content }) {
  const [way, setWay] = useState(0), [asked, ask] = useState(false), [fixed, fix] = useState(false), [her, setHer] = useState(true);
  const right = way === 2 || fixed, answer = way === 0 || asked;
  return <><div className="three">{c.ways.map(([h, p], i) => <button key={h} aria-pressed={i === way} onClick={() => { setWay(i); ask(false); fix(false); }}><b>{h}</b>{p}{i === 2 && <span className="new">{c.isNew}</span>}</button>)}</div>
    <div className="try"><div className="fd"><div lang="en">The release will {right ? <ins>depend on</ins> : <u className="u">depend of</u>} the last review.</div>
      {!right && <div className="note-box">{answer ? <><b lang="en"><del>depend of</del> → <ins>depend on</ins></b><span className="t2">{c.why}</span></> : <b>{c.hint}</b>}<button className="btn pri" onClick={() => (answer ? fix(true) : ask(true))}>{answer ? c.fix : c.show}</button></div>}
      {her ? <Margo face={right ? "good" : "found"} /> : <span className={`count${right ? " ok" : ""}`}>{right ? "✓" : 1}</span>}</div>
      <label className="sw2"><input type="checkbox" className="switch" checked={her} onChange={(e) => setHer(e.target.checked)} />{c.inField}</label></div></>;
}

function Privacy({ locale }: { locale: Locale }) {
  const p = PRIVACY[locale];
  return <article className="policy"><h1>{p.title}</h1><p className="ld">{p.lead}</p>{p.sections.map(([h, list]) => <section key={h}><h2>{h}</h2><ul>{list.map((x) => <li key={x}>{x}</li>)}</ul></section>)}<p>{p.contact[0]} <a href={`${GITHUB}/issues`}>{p.contact[1]}</a>.</p><p className="t2 sm">{p.updated}</p></article>;
}
