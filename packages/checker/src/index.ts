// Checking and rewriting a text with a language model, shared by the api (on request) and the worker (samples sent
// without issues). Nothing here stores anything.
import { CATEGORIES } from "@inmargin/contract";
import { keepTerms, sparing, termsIn } from "./dictionary";
import { fakeCheck, fakeReply, fakeRewrite } from "./fake";
import * as llm from "./llm";
import { locate, type Found, type IssueT } from "./locate";
import { prompt, render } from "./prompts";

export { LlmError, enabled, MODEL } from "./llm";
export const FAKE_LABEL = llm.FAKE ? "fake" : llm.MODEL;
export { cleanTerm, termKey } from "./dictionary";
export { core, locate, patternKey, sentenceAt, words, type IssueT } from "./locate";
export { prompt, render, forgetPrompts } from "./prompts";
export { baseLanguage, issueRecords, pointsAt, type IssueIn } from "./records";

export type CheckInput = { text: string; app?: string | null; language?: string | null; native_language?: string | null; hint_language?: string | null;
  /** The writer's dictionary, whole: only the terms in the text are used. */
  dictionary?: string[];
  /** The conversation the text answers, as read from the screen. */
  context?: string | null };
export type CheckOutput = { language: string; issues: IssueT[]; rewrite: string | null; tone: string | null; model: string; took_ms: number };

const ISSUE_SCHEMA = {
  type: "object",
  additionalProperties: false,
  required: ["original", "occurrence", "fix", "category", "severity", "hint", "explanation"],
  properties: {
    original: { type: "string", description: "The span that is wrong, copied exactly from the text: the fewest words that still show the mistake on their own (\"depend of\", not \"of\")" },
    occurrence: { type: "integer", description: "1 for the first time this exact span appears in the text, 2 for the second…" },
    fix: { type: "string", description: "What replaces `original`, nothing more" },
    category: { type: "string", enum: [...CATEGORIES] },
    severity: { type: "string", enum: ["error", "suggestion"] },
    hint: { type: "string", description: "One short question or nudge that points at what to look at, so the writer can find the fix alone. Never contains the fix, and doesn't state the rule that gives it away (that is the explanation's job)" },
    explanation: { type: "string", description: "One or two sentences on why" },
  },
};

/** What others wrote is data: shown to the model between marks it can't close, since it has no angle brackets left. */
const quoteBlock = (name: string, text: string) => `<${name}>\n${text.replace(/</g, "‹").replace(/>/g, "›")}\n</${name}>`;

const CHECK_SCHEMA = {
  name: "check",
  schema: {
    type: "object", additionalProperties: false, required: ["language", "issues", "rewrite", "tone"],
    properties: {
      language: { type: "string", description: "The text's language, ISO 639-1 (en, pt, es…)" },
      issues: { type: "array", items: ISSUE_SCHEMA },
      rewrite: { type: ["string", "null"], description: "The whole text as a fluent native writer would put it, same meaning and tone; null if it already reads naturally" },
      tone: { type: "string", description: "How the text sounds to who reads it: two to six words, in the language of the hints" },
    },
  },
};

const NAMES: Record<string, string> = {
  english: "en", portuguese: "pt", "português": "pt", spanish: "es", "español": "es", french: "fr", "français": "fr",
  german: "de", deutsch: "de", italian: "it", dutch: "nl", japanese: "ja", chinese: "zh", korean: "ko", russian: "ru",
  hindi: "hi", arabic: "ar", polish: "pl", turkish: "tr", swedish: "sv",
};
/** A language as its two-letter base: "pt-BR" → "pt", "English" → "en" (models sometimes answer with names). */
const base = (l?: string | null) => {
  const t = l?.trim().toLowerCase();
  if (!t) return undefined;
  // "pt-BR", "Portuguese (Brazil)": the first word, by its code or its name.
  const first = t.split(/[-_ (]/)[0]!;
  return NAMES[t] ?? NAMES[first] ?? first;
};

/** A hint that names the fix is an answer: models slip; the product doesn't. Replaced by a nudge for its kind. */
const NUDGE: Record<string, string> = {
  grammar: "Something in the grammar here isn't right.", preposition: "Check the preposition here.", article: "Check the article here.",
  verb_tense: "Check the verb form here.", word_choice: "Is this the word you mean?", collocation: "Do these words usually go together?",
  word_order: "Check the order of these words.", false_friend: "Does this word mean what you think it means?",
  spelling: "Check how this is spelled.", punctuation: "Check the punctuation or capitals here.", tone: "How could this read to someone else?",
  clarity: "Could this be clearer?", context: "Does this agree with the messages above?", other: "Something here could be better.",
};
function hintFirst(i: IssueT): IssueT {
  const fix = i.fix.trim().toLowerCase();
  const gives = fix.length > 1 && !i.original.toLowerCase().includes(fix) && i.hint.toLowerCase().includes(fix);
  return gives ? { ...i, hint: NUDGE[i.category] ?? NUDGE.other! } : i;
}

/** The dictionary's terms in this text, as the prompts quote them; undefined when there are none. */
const quoted = (text: string, dictionary: string[] = []) => termsIn(text, dictionary).map((t) => `"${t}"`).join(", ") || undefined;

/** The check's instructions, from prompts/check.md. */
export const system = (i: CheckInput) => {
  const own = !!base(i.language) && base(i.language) === base(i.native_language);
  return render(prompt("check"), {
    app: i.app, language: i.language, native_language: i.native_language ?? "another language", own_language: own,
    // In the writer's own language, hints in it too; else as they asked (English by default).
    hint_language: own ? `the text's language` : (i.hint_language ?? "English"),
    terms: quoted(i.text, i.dictionary), context: !!i.context?.trim(),
  });
};

export async function check(i: CheckInput): Promise<CheckOutput> {
  const t0 = performance.now();
  const terms = termsIn(i.text, i.dictionary ?? []);
  const context = i.context?.trim();
  const { issues, rewrite, language, tone } = llm.FAKE
    ? fakeCheck(i.text, terms, context)
    // Someone is waiting for the underlines: past 9 s, the fallback model instead.
    : await llm.ask<{ issues: Found[]; rewrite: string | null; language: string; tone: string }>(system(i),
        context ? `${quoteBlock("conversation", context)}\n\n<text>\n${i.text}\n</text>` : i.text, CHECK_SCHEMA, 9_000);
  const placed = locate(i.text, issues.filter((x) => (CATEGORIES as readonly string[]).includes(x.category) && (context || x.category !== "context")), (x) => sparing(i.text, x, terms)).map(hintFirst);
  // A smoother version that lost a term isn't offered: the fixes alone are.
  const smooth = rewrite ? keepTerms(rewrite, i.text, terms) : null;
  return {
    // The device's detection when it had one (it saw the whole text), else the model's.
    language: base(i.language) ?? base(language) ?? "und",
    issues: placed,
    rewrite: smooth && !smooth.lost.length && smooth.text.trim() !== i.text.trim() ? smooth.text : null,
    tone: tone?.trim().slice(0, 80) || null,
    model: llm.FAKE ? "fake" : llm.MODEL,
    took_ms: Math.round(performance.now() - t0),
  };
}

const REWRITE_SCHEMA = {
  name: "rewrite",
  schema: { type: "object", additionalProperties: false, required: ["text"], properties: { text: { type: "string" } } },
};

export type RewriteInput = { text: string; tone: string; native_language?: string | null; dictionary?: string[] };

/** The rewrite's instructions, from prompts/rewrite.md. */
export const rewriteSystem = (i: RewriteInput) => render(prompt("rewrite"), { tone: i.tone, terms: quoted(i.text, i.dictionary) });

export async function rewrite(i: RewriteInput) {
  const t0 = performance.now();
  const terms = termsIn(i.text, i.dictionary ?? []);
  const text = llm.FAKE
    ? fakeRewrite(i.text, i.tone, terms)
    : (await llm.ask<{ text: string }>(rewriteSystem(i), i.text, REWRITE_SCHEMA)).text;
  return { text: keepTerms(text, i.text, terms).text, model: llm.FAKE ? "fake" : llm.MODEL, took_ms: Math.round(performance.now() - t0) };
}

const REPLY_SCHEMA = {
  name: "reply",
  schema: {
    type: "object", additionalProperties: false, required: ["replies"],
    properties: {
      replies: {
        type: "array",
        items: {
          type: "object", additionalProperties: false, required: ["intent", "text"],
          properties: {
            intent: { type: "string", description: "What this answer says, in at most six words of the writer's first language, as the writer would say it" },
            text: { type: "string", description: "The answer itself, ready to send, in the conversation's language" },
          },
        },
      },
    },
  },
};

export type ReplyInput = { conversation: string; intent?: string | null; app?: string | null; native_language?: string | null; dictionary?: string[];
  /** Texts the writer sent lately: how they write, never what to say. */
  own?: string[] };

/** The instructions for a drafted answer, from prompts/reply.md. */
export const replySystem = (i: ReplyInput) =>
  render(prompt("reply"), { app: i.app, native_language: i.native_language ?? "English", intent: !!i.intent?.trim(), own: !!i.own?.length, terms: (i.dictionary ?? []).map((t) => `"${t}"`).join(", ") });

export async function reply(i: ReplyInput) {
  const t0 = performance.now(), intent = i.intent?.trim();
  const user = [quoteBlock("conversation", i.conversation), ...(i.own?.length ? [quoteBlock("own_texts", i.own.join("\n---\n"))] : []), ...(intent ? [quoteBlock("intent", intent)] : [])].join("\n\n");
  const { replies } = llm.FAKE ? fakeReply(i.conversation, intent) : await llm.ask<{ replies: { intent: string; text: string }[] }>(replySystem(i), user, REPLY_SCHEMA);
  return {
    replies: replies.filter((r) => r.text.trim()).slice(0, intent ? 1 : 3).map((r) => ({ intent: r.intent.trim() || (intent ?? ""), text: r.text.trim() })),
    own_texts: i.own?.length ?? 0, model: llm.FAKE ? "fake" : llm.MODEL, took_ms: Math.round(performance.now() - t0),
  };
}
