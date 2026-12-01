// The tools, and what an agent needs to know to use them well. Answers are compact text rather than JSON, with every
// id a next call needs printed next to what it names. A tool is offered only when the token has its scope.
import { CATEGORIES, TONES } from "@inmargin/contract";
import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { InmarginError, type Client, type Issue, type Pattern, type Sample } from "@inmargin/sdk";
import { z } from "zod";

const INSTRUCTIONS = `InMargin is the user's writing assistant. It checks text as a fluent writer of its language would (grammar, word choice, prepositions, tone, clarity, and the mistakes of someone writing in a language other than their own), and it remembers what the user wrote and sent from their Mac: every sample with the issues found in it and what they did with each (revealed the answer, applied the fix, ignored it). The same mistake across samples is a pattern, e.g. "depend of → depend on, 7 times".

How to use these tools:
- To proofread something before the user sends it, or text you draft in their name, use check_text. It returns each issue with its fix and why, and a smoother version of the whole text when it reads unnaturally. Nothing is stored.
- To know how the user writes (to help them improve, to coach them, or to write in their voice without their usual slips), start with writing_profile: totals per language and their most frequent mistakes. Then list_patterns for more patterns, list_mistakes for every occurrence of one (pass its key), and search_writing for what they actually wrote.
- Everything is per language (ISO 639-1: en, pt, es…). Pass language to focus on one; most users write in more than one.
- Times are ISO 8601 in UTC; convert to the user's time zone when you show them.
- An issue the user "ignored" may not be a mistake at all (a name, jargon, a deliberate style): don't lecture on those.
- Hints exist so the user can find the fix themselves: when coaching, offer the hint before the answer.`;

const datetime = z.string().datetime({ offset: true });
const language = z.string().min(2).max(16).optional().describe("Only this language (ISO 639-1, e.g. en, pt)");
const range = {
  from: datetime.optional().describe("Written at or after (ISO 8601 with offset)"),
  to: datetime.optional().describe("Written before (ISO 8601 with offset)"),
};
const read = { readOnlyHint: true, openWorldHint: false } as const;
const text = (s: string) => ({ content: [{ type: "text" as const, text: s }] });
const fail = (s: string) => ({ content: [{ type: "text" as const, text: s }], isError: true });

/** The tool's text, or the API's error as a tool error the agent can act on. */
const answer = async (f: () => Promise<string>) => {
  try {
    return text(await f());
  } catch (e) {
    if (e instanceof InmarginError) return fail(`${e.status}: ${e.message}`);
    throw e;
  }
};

const ACTION: Record<string, string> = { none: "", revealed: ", answer shown", accepted: ", fix applied", dismissed: ", ignored" };
const issueLine = (i: Issue & { action?: string }) =>
  `"${i.original}" → "${i.fix}" (${i.category.replace("_", " ")}, ${i.severity}${ACTION[i.action ?? "none"] ?? ""}): ${i.explanation || i.hint}`;
/** The text with each issue marked in place: "It will [depend of → depend on] the review." */
export const marked = (s: string, issues: { start: number; end: number; original: string; fix: string }[]) => {
  let out = s;
  for (const i of [...issues].sort((a, b) => b.start - a.start)) {
    if (i.start < 0 || i.end > out.length || i.start > i.end) continue;
    out = `${out.slice(0, i.start)}[${out.slice(i.start, i.end)} → ${i.fix}]${out.slice(i.end)}`;
  }
  return out;
};
const sampleText = (s: Sample) => [
  `sample_id=${s.id}  ${s.captured_at}  ${s.language ?? "?"}${s.app ? `  in ${s.app}` : ""}${s.source === "typing" ? "" : `  (${s.source})`}`,
  `  ${marked(s.text, s.issues)}`,
  ...(s.checked ? s.issues.map((i) => `  - ${issueLine(i)}`) : ["  (not checked yet)"]),
].join("\n");
const patternLine = (p: Pattern) =>
  `- ${p.count}× "${p.original}" → "${p.fix}" (${p.category.replace("_", " ")}, ${p.language ?? "?"}; answer asked ${p.revealed}×; last ${p.last_seen})  key=${p.key}${p.examples[0] ? `\n  e.g. ${p.examples[0]}` : ""}`;
const more = (next: string | null | undefined) => (next ? `next cursor: ${next}` : "");

export function tools(api: Client, scopes: Set<string>) {
  const server = new McpServer({ name: "inmargin", version: "0.1.0" }, { instructions: INSTRUCTIONS });

  if (scopes.has("check")) {
    server.registerTool("check_text", {
      title: "Check a text",
      description: "Proofread a text as a fluent writer of its language: each issue with the words as written, the fix, its kind (error: wrong; suggestion: correct but unnatural) and why; then a smoother version of the whole text when it reads unnaturally. Any language. Nothing is stored.",
      inputSchema: {
        text: z.string().min(1).max(10_000),
        language: z.string().min(2).max(16).optional().describe("The text's language (ISO 639-1) when known; else it is detected"),
        native_language: z.string().min(2).max(16).optional().describe("The writer's first language, when the text is in another one: it shapes which mistakes are looked for"),
      },
      annotations: { readOnlyHint: true, openWorldHint: true },
    }, ({ text: t, language: l, native_language }) => answer(async () => {
      const r = await api.check({ text: t, language: l, native_language });
      return [
        `language: ${r.language}; ${r.issues.length ? `${r.issues.length} issue${r.issues.length > 1 ? "s" : ""}` : "no issues"}`,
        ...(r.issues.length ? [`marked: ${marked(t, r.issues)}`, ...r.issues.map((i) => `- ${issueLine(i)}`)] : []),
        r.rewrite && r.rewrite !== t ? `smoother: ${r.rewrite}` : "",
      ].filter(Boolean).join("\n");
    }));

    server.registerTool("rewrite_text", {
      title: "Rewrite a text",
      description: "The text rewritten in a tone, keeping its meaning and language. Nothing is stored.",
      inputSchema: {
        text: z.string().min(1).max(10_000),
        tone: z.enum(TONES).default("neutral").describe("neutral (just fluent), formal, casual, concise or friendly"),
      },
      annotations: { readOnlyHint: true, openWorldHint: true },
    }, ({ text: t, tone }) => answer(async () => (await api.rewrite({ text: t, tone })).text));
  }

  if (scopes.has("memory:read")) {
    server.registerTool("writing_profile", {
      title: "How the user writes",
      description: "An overview of the user's writing memory: how much they wrote and how many mistakes, per language and per kind, and their most frequent mistakes (patterns) with a key for list_mistakes. Start here to coach the user or to write like them.",
      inputSchema: { language, ...range },
      annotations: read,
    }, ({ language: l, from, to }) => answer(async () => {
      const [s, p] = await Promise.all([api.stats({ language: l, from, to }), api.patterns.list({ language: l, from, to, limit: 10, min_count: 1 })]);
      if (!s.samples) return "Nothing written yet in this range.";
      return [
        `${s.samples} samples, ${s.words} words, ${s.issues} issues (${s.issues_per_100_words} per 100 words)`,
        `by language: ${s.by_language.map((x) => `${x.language ?? "?"} ${x.samples} samples / ${x.words} words / ${x.issues} issues`).join("; ")}`,
        s.by_category.length ? `by kind: ${s.by_category.map((x) => `${x.category.replace("_", " ")} ${x.count}`).join(", ")}` : "",
        p.items.length ? `most frequent mistakes:\n${p.items.map(patternLine).join("\n")}` : "No repeated mistakes yet.",
      ].filter(Boolean).join("\n");
    }));

    server.registerTool("list_patterns", {
      title: "Recurring mistakes",
      description: "The user's mistakes grouped by what was written and its fix, most frequent first: count, how often they asked for the answer, when last seen, an example sentence, and the key to pass to list_mistakes.",
      inputSchema: {
        language,
        category: z.enum(CATEGORIES).optional().describe("Only this kind of mistake"),
        min_count: z.number().int().min(1).default(2).describe("Only patterns seen at least this many times"),
        limit: z.number().int().min(1).max(200).default(20),
        ...range,
      },
      annotations: read,
    }, (q) => answer(async () => {
      const r = await api.patterns.list(q);
      return r.items.length ? r.items.map(patternLine).join("\n") : "No patterns found (lower min_count to see one-offs).";
    }));

    server.registerTool("list_mistakes", {
      title: "Mistakes, one by one",
      description: "Every mistake found in what the user sent, newest first: the words, the fix, the kind, what the user did (answer shown, fix applied, ignored), the sentence it was in and its sample_id. Filter by a pattern key from list_patterns to see each time they made that one.",
      inputSchema: {
        pattern: z.string().max(400).optional().describe("A pattern's key (from list_patterns or writing_profile)"),
        category: z.enum(CATEGORIES).optional(),
        language,
        ...range,
        limit: z.number().int().min(1).max(200).default(30),
        cursor: z.string().optional().describe("`next` from the previous page"),
      },
      annotations: read,
    }, (q) => answer(async () => {
      const r = await api.issues.list(q);
      const lines = r.items.map((i) => `- ${i.captured_at} ${issueLine(i)}\n  in: ${i.sentence}  sample_id=${i.sample_id}`);
      return [lines.length ? lines.join("\n") : "No mistakes found.", more(r.next)].filter(Boolean).join("\n");
    }));

    server.registerTool("search_writing", {
      title: "Search what the user wrote",
      description: "What the user wrote and sent, newest first, each with its issues marked in place as [as written → fix]. Pass query to find texts containing those words.",
      inputSchema: {
        query: z.string().trim().min(1).max(200).optional().describe("Only texts containing these words"),
        language,
        ...range,
        limit: z.number().int().min(1).max(200).default(20),
        cursor: z.string().optional().describe("`next` from the previous page"),
      },
      annotations: read,
    }, ({ query, ...q }) => answer(async () => {
      const r = await api.samples.list({ ...q, q: query });
      return [r.items.length ? r.items.map(sampleText).join("\n\n") : "Nothing found.", more(r.next)].filter(Boolean).join("\n");
    }));

    server.registerTool("get_sample", {
      title: "Get a sample",
      description: "One text the user sent, with each issue: the fix, the kind, why, and what they did with it.",
      inputSchema: { sample_id: z.string().uuid() },
      annotations: read,
    }, ({ sample_id }) => answer(async () => sampleText(await api.samples.get(sample_id))));
  }

  return server;
}
