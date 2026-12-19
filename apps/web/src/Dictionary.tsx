// The writer's dictionary: names and terms the checks leave alone, in every app and language.
import { InmarginError, type Schemas } from "@inmargin/sdk";
import { useEffect, useState } from "react";
import { api } from "./api";
import { useT } from "./i18n";

type Term = Schemas["Term"];
const byName = (a: Term, b: Term) => a.term.localeCompare(b.term, undefined, { sensitivity: "base" });

export function Dictionary() {
  const { t } = useT();
  const [items, setItems] = useState<Term[] | null>(null);
  const [term, setTerm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const fail = (e: Error) => setError(e.message);
  useEffect(() => { api.dictionary.list().then((r) => setItems(r.items.sort(byName)), fail); }, []);

  const add = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/[\p{L}\p{N}]/u.test(term)) return;
    setError(null);
    api.dictionary.add({ term }).then((added) => {
      setItems((old) => [...(old ?? []).filter((x) => x.id !== added.id), added].sort(byName));
      setTerm("");
    }, fail);
  };
  const remove = (gone: Term) => {
    setError(null);
    // Already gone (removed elsewhere meanwhile) is removed.
    api.dictionary.delete(gone.id).catch((e) => { if (!(e instanceof InmarginError && e.status === 404)) throw e; }).then(() => setItems((old) => old?.filter((x) => x.id !== gone.id) ?? null), fail);
  };

  return (
    <article className="dictionary">
      <h1>{t("p_dictionary")}</h1>
      <p className="t2">{t("p_dict_sub")}</p>
      <form onSubmit={add}>
        <input className="field" placeholder={t("p_dict_term")} aria-label={t("p_dict_term")} maxLength={100} value={term} onChange={(e) => setTerm(e.target.value)} />
        <button className="btn">{t("add")}</button>
      </form>
      {error && <p className="error" role="alert">{error}</p>}
      {!items ? !error && <p className="t2 loading">{t("loading")}</p>
        : !items.length ? <p className="t2">{t("p_dict_none")}</p>
        // Not a double click's second one: the list has moved, it would remove the next term.
        : <ul className="group">{items.map((x) => <li className="row" key={x.id}><span>{x.term}</span><button className="btn gh" aria-label={t("p_dict_remove", { term: x.term })} onClick={(e) => { if (e.detail < 2) remove(x); }}>{t("remove")}</button></li>)}</ul>}
    </article>
  );
}
