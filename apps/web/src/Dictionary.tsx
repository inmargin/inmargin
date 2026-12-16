// The writer's dictionary: names and terms the checks leave alone, in every app and language.
import { InmarginError, type Schemas } from "@inmargin/sdk";
import { useEffect, useState } from "react";
import { api } from "./api";

type Term = Schemas["Term"];
const byName = (a: Term, b: Term) => a.term.localeCompare(b.term, undefined, { sensitivity: "base" });

export function Dictionary() {
  const [items, setItems] = useState<Term[] | null>(null);
  const [term, setTerm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const fail = (e: Error) => setError(e.message);
  useEffect(() => { api.dictionary.list().then((r) => setItems(r.items.sort(byName)), fail); }, []);

  const add = (e: React.FormEvent) => {
    e.preventDefault();
    if (!/[\p{L}\p{N}]/u.test(term)) return;
    setError(null);
    api.dictionary.add({ term }).then((t) => {
      setItems((old) => [...(old ?? []).filter((x) => x.id !== t.id), t].sort(byName));
      setTerm("");
    }, fail);
  };
  const remove = (t: Term) => {
    setError(null);
    // Already gone (removed elsewhere meanwhile) is removed.
    api.dictionary.delete(t.id).catch((e) => { if (!(e instanceof InmarginError && e.status === 404)) throw e; }).then(() => setItems((old) => old?.filter((x) => x.id !== t.id) ?? null), fail);
  };

  return (
    <article className="dictionary">
      <h1>Dictionary</h1>
      <p className="trend">Names and terms that are right as you write them. They are never marked, and every version of a text keeps them.</p>
      <form onSubmit={add}>
        <input placeholder="A name or a term" aria-label="A name or a term" maxLength={100} value={term} onChange={(e) => setTerm(e.target.value)} />
        <button>Add</button>
      </form>
      {error && <p className="error">{error}</p>}
      {!items ? !error && <p className="muted loading">Loading…</p>
        : !items.length ? <p className="muted">Nothing here yet. You can also add a word from the card InMargin opens on it.</p>
        // Not a double click's second one: the list has moved, it would remove the next term.
        : <ul>{items.map((t) => <li key={t.id}><span>{t.term}</span><button className="quiet" aria-label={`Remove ${t.term}`} onClick={(e) => { if (e.detail < 2) remove(t); }}>Remove</button></li>)}</ul>}
    </article>
  );
}
