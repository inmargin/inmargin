import { LOCALE_NAMES, LOCALES, type Key, type Locale } from "@inmargin/i18n";
import { Logo, Margo, watchPointer } from "@inmargin/ui";
import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Agents } from "./Agents";
import { api } from "./api";
import { completeSignIn, signedIn, signIn, signOut } from "./auth";
import { Dictionary } from "./Dictionary";
import { Home } from "./Home";
import { setLocale, useT } from "./i18n";
import { Mistakes, Pattern } from "./Mistakes";
import { link, navigate, usePath } from "./router";
import { Writing } from "./Writing";
import "@inmargin/ui/styles.css";
import "./styles.css";

function Callback() {
  const { t } = useT(), [error, setError] = useState<string | null>(null);
  useEffect(() => { completeSignIn().then((to) => navigate(to), (e: Error) => setError(e.message)); }, []);
  return <div className="center">{error ? <><p className="error" role="alert">{error}</p><button className="btn pri" onClick={() => signIn("/")}>{t("p_sign_again")}</button></> : <p className="t2">{t("p_signing")}</p>}</div>;
}

function Welcome() {
  const { t } = useT();
  return <div className="center"><Margo /><h1><Logo /></h1><p>{t("p_welcome")}</p><button className="btn pri" onClick={() => signIn()}>{t("sign_in")}</button><Language /></div>;
}

const Language = () => {
  const { t, locale } = useT();
  return <select className="field lang" aria-label={t("language")} value={locale} onChange={(e) => setLocale(e.target.value as Locale)}>{LOCALES.map((l) => <option key={l} value={l}>{LOCALE_NAMES[l]}</option>)}</select>;
};

const PAGES: [string, Key][] = [["/", "p_home"], ["/writing", "p_writing"], ["/mistakes", "p_mistakes"], ["/dictionary", "p_dictionary"], ["/agents", "p_agents"]];

function App() {
  const { t, languageName } = useT();
  const full = usePath();
  const [path, search] = full.split("?") as [string, string | undefined];
  const params = new URLSearchParams(search);
  const lang = params.get("lang") ?? undefined;
  const [languages, setLanguages] = useState<string[]>([]);
  useEffect(() => {
    if (!signedIn() || path.startsWith("/callback")) return;
    api.stats().then((s) => setLanguages(s.by_language.map((l) => l.language ?? "und").filter((l) => l !== "und")), () => {});
  }, [path]);
  if (path.startsWith("/callback")) return <Callback />;
  if (!signedIn()) return <Welcome />;

  /** A path in the app, keeping the language filter. */
  const to = (p: string, l = lang) => (l ? `${p}${p.includes("?") ? "&" : "?"}lang=${l}` : p);
  const section = path === "/" ? "/" : `/${path.split("/")[1]}`;
  const pattern = path.match(/^\/mistakes\/(.+)$/)?.[1];
  const page = section === "/writing" ? <Writing lang={lang} q={params.get("q") ?? ""} to={to} />
    : pattern ? <Pattern patternKey={decodeURIComponent(pattern)} lang={lang} to={to} />
    : section === "/mistakes" ? <Mistakes lang={lang} to={to} />
    : section === "/dictionary" ? <Dictionary /> : section === "/agents" ? <Agents /> : <Home lang={lang} to={to} />;
  return (
    <div className="shell">
      <nav className="side">
        <a className="home-link" aria-label="InMargin" {...link(to("/"))}><Logo /></a>
        <ul>{PAGES.map(([p, name]) => <li key={p} className={p === "/dictionary" ? "apart" : ""}><a aria-current={section === p ? "page" : undefined} {...link(to(p))}>{t(name)}</a></li>)}</ul>
        <div className="foot"><Language /><button className="btn gh" onClick={() => signOut()}>{t("sign_out")}</button></div>
      </nav>
      <main>
        {section !== "/agents" && section !== "/dictionary" && languages.length > 1 && (
          <div className="seg langs" role="group" aria-label={t("language")}>
            {[undefined, ...languages].map((l) => <a key={l ?? "all"} aria-current={l === lang ? "true" : undefined} {...link(to(path + (params.get("q") ? `?q=${encodeURIComponent(params.get("q")!)}` : ""), l ?? ""))}>{l ? languageName(l) : t("p_all_languages")}</a>)}
          </div>
        )}
        {page}
      </main>
    </div>
  );
}

watchPointer();
createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);
