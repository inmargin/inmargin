#!/usr/bin/env node
// inmargin: the InMargin API from a terminal, for people and for agents. Every command is one or two calls of
// @inmargin/sdk; --json prints what the API answered.
import { createClient, InmarginError, issueText, marked, type Pattern } from "@inmargin/sdk";
import { AuthError, known, login, logout, server, token, use } from "./session";

const HELP = `inmargin — check your writing, and see how you write

Usage: inmargin <command> [args] [--json] [--server <api url>]

  check [text]                find mistakes: each with its fix and why, and a smoother version of the whole text
                              [--lang en] [--native pt-BR: your first language, when the text is in another]
  rewrite [text]              the text rewritten   [--tone neutral|formal|casual|concise|friendly]
                              (check and rewrite read the text from stdin when it isn't given, and store nothing)

  stats                       how much you wrote and how many mistakes, by language and kind
                              [--lang en] [--from <date>] [--to <date>]
  patterns                    the mistakes you repeat, most frequent first
                              [--min n: seen at least n times, 2 by default] [--category c] [--lang en]
                              [--from <date>] [--to <date>] [--limit n]
  mistakes [pattern key]      every mistake, newest first, with its sentence; with a key from patterns, only that one
                              [--category c] [--lang en] [--from <date>] [--to <date>] [--limit n] [--cursor c]
  search [words…]             what you wrote, newest first, mistakes marked; with words, only texts containing them
                              [--lang en] [--from <date>] [--to <date>] [--limit n] [--cursor c]

  login                       sign in (opens the browser; on another computer, paste the address it ends on)
  logout                      forget this server's sign-in
  whoami                      who you are signed in as
  server [api url]            the servers you signed in to; with an address, switch to it

Dates: 2026-10-20, 2026-10-20T14:00:00-03:00, today, yesterday, or 7d (7 days ago).
Server: --server, else INMARGIN_URL, else the last one signed in to, else https://api.inmargin.dev.
INMARGIN_TOKEN, when set, is used as the token.
Exit codes: 0 ok, 1 failed, 2 wrong usage, 3 not signed in (or not allowed), 4 not found.`;

const FLAGS = ["json", "help", "server", "lang", "native", "tone", "from", "to", "min", "category", "limit", "cursor"] as const;
type Flag = (typeof FLAGS)[number];

class Exit extends Error {
  constructor(message: string, readonly code: number) { super(message); }
}

/** `--` ends the flags: what follows is text, even starting with dashes. */
function parse(argv: string[]) {
  const args: string[] = [];
  const flags: Partial<Record<Flag, string>> = {};
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i]!;
    if (a === "--") { args.push(...argv.slice(i + 1)); break; }
    if (a === "-h") { flags.help = "true"; continue; }
    if (!a.startsWith("--")) { args.push(a); continue; }
    const eq = a.indexOf("=");
    const name = a.slice(2, eq < 0 ? undefined : eq) as Flag;
    if (!FLAGS.includes(name)) throw new Exit(`unknown option --${name}; see inmargin --help`, 2);
    const value = eq >= 0 ? a.slice(eq + 1) : name === "json" || name === "help" ? "true" : argv[++i];
    if (!value) throw new Exit(`--${name} needs a value; see inmargin --help`, 2);
    flags[name] = value;
  }
  return { args, flags };
}

/** A date as the API takes it (ISO with offset); a bare date is local midnight. */
function when(s: string | undefined): string | undefined {
  if (s === undefined) return undefined;
  const day = (ago: number) => { const d = new Date(); return new Date(d.getFullYear(), d.getMonth(), d.getDate() - ago).toISOString(); };
  if (s === "today") return day(0);
  if (s === "yesterday") return day(1);
  if (/^\d+d$/.test(s)) return day(parseInt(s));
  const t = new Date(/^\d{4}-\d{2}-\d{2}$/.test(s) ? `${s}T00:00:00` : s);
  if (Number.isNaN(t.getTime())) throw new Exit(`not a date: ${s}`, 2);
  return t.toISOString();
}

function number(s: string | undefined, flag: string): number | undefined {
  if (s === undefined) return undefined;
  if (!/^\d+$/.test(s)) throw new Exit(`--${flag} is a number, not ${s}`, 2);
  return Number(s);
}

/** The text to work on: the arguments, else stdin. */
async function input(args: string[], cmd: string): Promise<string> {
  let s = args.join(" ");
  if (!args.length || s === "-") {
    if (process.stdin.isTTY) throw new Exit(`${cmd} needs a text: inmargin ${cmd} "…", or pipe it in`, 2);
    s = "";
    process.stdin.setEncoding("utf8");
    for await (const chunk of process.stdin) s += chunk;
    s = s.replace(/\r?\n$/, "");
  }
  if (!s.trim()) throw new Exit(`${cmd} needs a text`, 2);
  return s;
}

/** The API's refusal as an exit code. */
function refused(e: InmarginError, api: string): Exit {
  if (e.status === 401) return new Exit(`not signed in to ${api}: ${e.message} (run \`inmargin login\`)`, 3);
  if (e.status === 403) return new Exit(`not allowed: ${e.message}`, 3);
  if (e.status === 400) return new Exit(e.message, 2);
  return new Exit(e.message, e.status === 404 ? 4 : 1);
}

const local = (iso: string) => new Date(iso).toLocaleString("sv-SE", { dateStyle: "short", timeStyle: "short" });
const words = (s: string) => s.replaceAll("_", " ");
const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
const lines = (...l: (string | false | null | undefined)[]) => l.filter(Boolean).join("\n");
const more = (next: string | null) => next && `more: --cursor '${next}'`;
const patternText = (p: Pattern) => lines(
  `${p.count}×  "${p.original}" → "${p.fix}"  (${words(p.category)}, ${p.language ?? "?"}, last ${local(p.last_seen)})`,
  p.examples[0] && `    e.g. ${p.examples[0]}`,
  `    key: ${p.key}`,
);

async function main(argv: string[]) {
  const { args: [cmd, ...rest], flags } = parse(argv);
  if (!cmd || cmd === "help" || flags.help) return console.log(HELP);
  const out = (data: unknown, text: string) => console.log(flags.json ? JSON.stringify(data, null, 2) : text);

  if (cmd === "server") {
    if (rest[0]) return console.error(`Now using ${await use(rest[0])}.`);
    const k = await known();
    return out(k, k.servers.map((s) => `${s.url === k.current ? "*" : " "} ${s.url}${s.signed_in ? "" : "  (signed out)"}`).join("\n")
      || "Not signed in yet: run `inmargin login`");
  }
  const base = await server(flags.server);
  if (cmd === "login") {
    await login(base, (s) => console.error(s));
    return console.error(`Signed in to ${base}.`);
  }
  if (cmd === "logout") {
    await logout(base);
    return console.error(`Signed out of ${base}.`);
  }

  const api = createClient({ baseUrl: base, token: () => token(base) });
  const range = { language: flags.lang, from: when(flags.from), to: when(flags.to) };
  const page = { limit: number(flags.limit, "limit"), cursor: flags.cursor };
  // The API checks the category and the tone, and says which exist.
  const category = flags.category as Pattern["category"] | undefined;
  try {
    switch (cmd) {
      case "whoami": {
        const me = await api.me();
        return out(me, `${me.subject} in workspace ${me.workspace}\nserver: ${base}`);
      }
      case "check": {
        const text = await input(rest, cmd);
        const r = await api.check({ text, language: flags.lang, native_language: flags.native });
        return out(r, lines(
          `${r.language}, ${r.issues.length ? count(r.issues.length, "issue") : "no issues"}`,
          r.issues.length > 0 && `\n${marked(text, r.issues)}\n`,
          ...r.issues.map((i) => `- ${issueText(i)}`),
          r.rewrite && r.rewrite !== text && `\nSmoother: ${r.rewrite}`,
        ));
      }
      case "rewrite": {
        const r = await api.rewrite({ text: await input(rest, cmd), tone: (flags.tone ?? "neutral") as "neutral" });
        return out(r, r.text);
      }
      case "stats": {
        const s = await api.stats(range);
        return out(s, s.samples === 0 ? "Nothing written." : lines(
          `${count(s.samples, "text")}, ${count(s.words, "word")}, ${count(s.issues, "mistake")} (${s.issues_per_100_words} per 100 words)`,
          "\nBy language",
          ...s.by_language.map((l) => `  ${l.language ?? "?"}: ${count(l.samples, "text")}, ${count(l.words, "word")}, ${count(l.issues, "mistake")}`),
          s.by_category.length > 0 && "\nBy kind",
          ...s.by_category.map((c) => `  ${words(c.category)}: ${c.count}`),
        ));
      }
      case "patterns": {
        const r = await api.patterns.list({ ...range, category, min_count: number(flags.min, "min") ?? 2, limit: page.limit });
        return out(r, r.items.map(patternText).join("\n") || "No repeated mistakes (--min 1 lists those made once).");
      }
      case "mistakes": {
        const r = await api.issues.list({ ...range, ...page, category, pattern: rest.join(" ") || undefined });
        return out(r, lines(
          ...r.items.map((i) => `${local(i.captured_at)}  ${issueText(i)}\n    in: ${i.sentence}`),
          !r.items.length && "No mistakes.",
          more(r.next),
        ));
      }
      case "search": {
        const r = await api.samples.list({ ...range, ...page, q: rest.join(" ") || undefined });
        return out(r, lines(
          ...r.items.map((s) => `${local(s.captured_at)}  ${s.language ?? "?"}${s.app ? `  ${s.app}` : ""}${s.checked ? "" : "  (not checked)"}\n    ${marked(s.text, s.issues).replaceAll("\n", "\n    ")}`),
          !r.items.length && "Nothing found.",
          more(r.next),
        ));
      }
      default:
        throw new Exit(`unknown command: ${cmd}; see inmargin --help`, 2);
    }
  } catch (e) {
    throw e instanceof InmarginError ? refused(e, base) : e;
  }
}

try {
  await main(process.argv.slice(2));
} catch (e) {
  console.error(`inmargin: ${(e as Error).message}`);
  process.exit(e instanceof Exit ? e.code : e instanceof AuthError ? 3 : 1);
}
