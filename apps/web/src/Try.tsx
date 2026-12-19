// The first day: write a sentence, see what the app would say. Then get the app.
import { Margo } from "@inmargin/ui";
import type { Schemas } from "@inmargin/sdk";
import { useState } from "react";
import { api } from "./api";
import { Marked, Notes } from "./Writing";
import { useT } from "./i18n";

const GET = "https://github.com/inmargin/inmargin/releases/latest/download/";
const NATIVE = { en: "en", pt: "pt-BR", es: "es" } as const;

export function Try() {
  const { t, locale } = useT();
  const [text, setText] = useState(t("p_first_sample"));
  const [state, setState] = useState<"" | "reading" | { error: string } | (Schemas["CheckResult"] & { of: string })>("");
  const [hover, setHover] = useState<number | null>(null);
  const check = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!text.trim()) return;
    setState("reading");
    await api.check({ text, native_language: NATIVE[locale], hint_language: locale }).then((r) => setState({ ...r, of: text }), (e: Error) => setState({ error: e.message }));
  };
  const got = typeof state === "object" && "of" in state ? state : null;
  return (
    <article className="first">
      <h1>{t("p_first")}</h1>
      <form onSubmit={check}>
        <label className="t2 sm" htmlFor="try">{t("p_first_label")}</label>
        <div className="box"><textarea id="try" className="field wrote" spellCheck={false} autoCorrect="off" rows={3} maxLength={2000} value={text} onChange={(e) => setText(e.target.value)} /><Margo face={state === "reading" ? "read" : got ? (got.issues.length ? "found" : "good") : "look"} /></div>
        <button className="btn pri" disabled={state === "reading"}>{t(state === "reading" ? "p_checking" : "p_check")}</button>
      </form>
      {typeof state === "object" && "error" in state && <p className="error" role="alert">{state.error}</p>}
      {got && <div className="entry" role="status">{got.issues.length
        ? <><div className="page"><p className="text wrote"><Marked text={got.of} issues={got.issues} hover={hover} setHover={setHover} /></p></div><Notes issues={got.issues} checked hover={hover} setHover={setHover} /></>
        : <p>{t("p_first_good")}</p>}</div>}
      <p className="t2">{t("p_first_then")}</p>
      <p className="get"><a className="btn" href={`${GET}InMargin.dmg`}>{t("p_get_mac")}</a> <a className="btn" href={`${GET}InMargin-setup.exe`}>{t("p_get_win")}</a></p>
    </article>
  );
}
