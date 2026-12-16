import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Agents } from "./Agents";
import { api } from "./api";
import { completeSignIn, signedIn, signIn, signOut } from "./auth";
import { Dictionary } from "./Dictionary";
import { languageName } from "./kinds";
import { Mistakes, Pattern } from "./Mistakes";
import { Overview } from "./Overview";
import { link, navigate, usePath } from "./router";
import { Writing } from "./Writing";
import "./styles.css";

function Callback() {
  const [error, setError] = useState<string | null>(null);
  useEffect(() => { completeSignIn().then((to) => navigate(to), (e: Error) => setError(e.message)); }, []);
  return <div className="center">{error ? <><p className="error">{error}</p><button onClick={() => signIn("/")}>Sign in again</button></> : <p className="muted">Signing in…</p>}</div>;
}

function Welcome() {
  return (
    <div className="center welcome">
      <h1 className="wordmark">InMargin</h1>
      <p>What you wrote, what you got wrong, and what keeps coming back.</p>
      <button className="primary" onClick={() => signIn()}>Sign in</button>
    </div>
  );
}

const PAGES = [
  { path: "/", name: "Overview" },
  { path: "/writing", name: "Writing" },
  { path: "/mistakes", name: "Mistakes" },
  { path: "/dictionary", name: "Dictionary" },
  { path: "/agents", name: "Agents" },
];

function App() {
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
  let page;
  if (section === "/writing") page = <Writing lang={lang} q={params.get("q") ?? ""} to={to} />;
  else if (pattern) page = <Pattern patternKey={decodeURIComponent(pattern)} lang={lang} to={to} />;
  else if (section === "/mistakes") page = <Mistakes lang={lang} to={to} />;
  else if (section === "/dictionary") page = <Dictionary />;
  else if (section === "/agents") page = <Agents />;
  else page = <Overview lang={lang} to={to} />;

  return (
    <div className="shell">
      <nav className="side">
        <a className="wordmark" {...link(to("/"))}>InMargin</a>
        <ul>
          {PAGES.map((p) => (
            <li key={p.path}><a className={section === p.path ? "on" : ""} aria-current={section === p.path ? "page" : undefined} {...link(to(p.path))}>{p.name}</a></li>
          ))}
        </ul>
        <button className="quiet signout" onClick={() => signOut()}>Sign out</button>
      </nav>
      <main>
        {section !== "/agents" && section !== "/dictionary" && languages.length > 1 && (
          <div className="langs" role="group" aria-label="Language">
            {[undefined, ...languages].map((l) => (
              <a key={l ?? "all"} className={l === lang ? "on" : ""} {...link(to(path + (params.get("q") ? `?q=${encodeURIComponent(params.get("q")!)}` : ""), l ?? ""))}>{l ? languageName(l) : "All languages"}</a>
            ))}
          </div>
        )}
        {page}
      </main>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<StrictMode><App /></StrictMode>);
