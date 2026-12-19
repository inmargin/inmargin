import { z } from "@hono/zod-openapi";

export const ErrorBody = z.object({ error: z.string(), message: z.string() }).openapi("Error");

export const Me = z.object({
  subject: z.string().openapi({ description: "The user id" }),
  workspace: z.string().openapi({ description: "The workspace the token acts in" }),
  scopes: z.array(z.string()),
  client: z.string().nullable().openapi({ description: "The OAuth client that obtained the token" }),
}).openapi("Me");

export const Page = <T extends z.ZodTypeAny>(item: T) => z.object({
  items: z.array(item),
  next: z.string().nullable().openapi({ description: "Cursor for the next page; null at the end" }),
});

const datetime = () => z.string().datetime({ offset: true });

export const CATEGORIES = [
  "grammar", "preposition", "article", "verb_tense", "word_choice", "collocation", "word_order",
  "false_friend", "spelling", "punctuation", "tone", "clarity", "context", "other",
] as const;
export const Category = z.enum(CATEGORIES).openapi("Category", { description: "What kind of mistake it is. context: right on its own, but it disagrees with the conversation around it (only when a check came with one)" });

/** Offsets are UTF-16 code units, as JavaScript strings and the macOS Accessibility API count them. */
export const Issue = z.object({
  start: z.number().int().min(0).openapi({ description: "Where `original` starts in the text, in UTF-16 code units" }),
  end: z.number().int().min(0).openapi({ description: "Where it ends (exclusive)" }),
  original: z.string().openapi({ description: "The text as written", example: "depend of" }),
  fix: z.string().openapi({ description: "What to write instead", example: "depend on" }),
  category: Category,
  severity: z.enum(["error", "suggestion"]).openapi({ description: "error: wrong; suggestion: correct but unnatural" }),
  hint: z.string().openapi({ description: "A nudge that does not give the answer away", example: "Check the preposition after this verb." }),
  explanation: z.string().openapi({ description: "Why, once the fix is shown" }),
}).openapi("Issue");

export const Language = z.string().min(2).max(16).openapi({ example: "pt-BR" });

export const CheckRequest = z.object({
  text: z.string().min(1).max(10_000),
  language: Language.nullish().openapi({ description: "The text's language when the client knows it (detected on the device); else the model tells" }),
  app: z.string().max(200).nullish().openapi({ description: "Where it is being written: a bundle id or a site", example: "com.tinyspeck.slackmacgap" }),
  native_language: Language.nullish().openapi({ description: "The writer's first language; shapes hints and the mistakes looked for" }),
  hint_language: Language.nullish().openapi({ description: "Language of hints and explanations for text in another language than the writer's own; text in their own language gets hints in it. Default English" }),
  context: z.string().max(6_000).nullish().openapi({ description: "The conversation the text answers, as it is on screen, oldest first: used to notice a wrong date, name or fact, never stored" }),
}).openapi("CheckRequest");

export const CheckResult = z.object({
  language: z.string().openapi({ description: "The text's language (ISO 639-1)", example: "en" }),
  issues: z.array(Issue),
  rewrite: z.string().nullable().openapi({ description: "The whole text as a fluent writer would say it, when it reads unnaturally; null when it is fine" }),
  tone: z.string().nullable().optional().openapi({ description: "How the text sounds to who reads it, in a few words of the hints' language", example: "Direct, a little impatient" }),
  model: z.string(),
  took_ms: z.number().int(),
}).openapi("CheckResult");

export const TONES = ["neutral", "formal", "casual", "concise", "friendly"] as const;
export const RewriteRequest = z.object({
  text: z.string().min(1).max(10_000),
  tone: z.enum(TONES).default("neutral"),
  native_language: Language.nullish(),
}).openapi("RewriteRequest");

export const RewriteResult = z.object({ text: z.string(), model: z.string(), took_ms: z.number().int() }).openapi("RewriteResult");

export const ReplyRequest = z.object({
  conversation: z.string().min(1).max(6_000).openapi({ description: "The messages to answer, as they are on screen, oldest first. Never stored" }),
  intent: z.string().max(1_000).nullish().openapi({ description: "What the writer wants to say, in any language. Without it, three different answers are offered" }),
  app: z.string().max(200).nullish(),
  native_language: Language.nullish().openapi({ description: "The writer's first language: what each answer means is told in it" }),
}).openapi("ReplyRequest");

export const ReplyResult = z.object({
  replies: z.array(z.object({
    intent: z.string().openapi({ description: "What this answer says, in a few words of the writer's first language", example: "Sim, mando na quarta" }),
    text: z.string().openapi({ description: "The answer, in the conversation's language" }),
  })).openapi({ description: "One with an intent, else up to three" }),
  own_texts: z.number().int().openapi({ description: "How many of the writer's own texts it was written to sound like (0 without the memory:read scope)" }),
  model: z.string(),
  took_ms: z.number().int(),
}).openapi("ReplyResult");

export const ACTIONS = ["none", "revealed", "accepted", "dismissed"] as const;
export const Action = z.enum(ACTIONS).openapi("Action", {
  description: "What the writer did with an issue: none, revealed (asked for the fix), accepted (applied it), dismissed",
});

export const SampleIssue = Issue.extend({ action: Action.default("none") }).openapi("SampleIssue");

export const SOURCES = ["typing", "rewrite", "manual"] as const;

export const CreateSample = z.object({
  id: z.string().uuid().openapi({ description: "Chosen by the client: sending it again is the same sample" }),
  text: z.string().min(1).max(20_000).openapi({ description: "The text as it was sent" }),
  original: z.string().max(20_000).nullish().openapi({ description: "For a rewrite: the text before it" }),
  app: z.string().max(200).nullish(),
  language: Language.nullish().openapi({ description: "The text's language (ISO 639-1), when known; the server's check tells otherwise" }),
  source: z.enum(SOURCES).default("typing"),
  captured_at: datetime(),
  issues: z.array(SampleIssue).max(200).nullable().openapi({
    description: "The issues found while writing, with what the writer did; offsets in `text` as sent, where an accepted issue spans its fix (it was applied). null: the server checks it",
  }),
}).openapi("CreateSample");

export const Sample = z.object({
  id: z.string().uuid(),
  text: z.string(),
  original: z.string().nullable(),
  app: z.string().nullable(),
  language: z.string().nullable(),
  source: z.enum(SOURCES),
  captured_at: datetime(),
  created_at: datetime(),
  checked: z.boolean().openapi({ description: "false until the server has checked a sample sent without issues. Where the server limits checks per day, a sample sent without issues after the writer's are used up is kept as sent, unchecked (it still counts in the memory, with no issues). Nothing rechecks it by itself: the answer is 200, and the desktop app doesn't send it again. Sending the same id again once the checks are back (an explicit retry) gets it checked" }),
  issues: z.array(SampleIssue),
}).openapi("Sample");

export const IssueOccurrence = SampleIssue.extend({
  id: z.string().uuid(),
  sample_id: z.string().uuid(),
  app: z.string().nullable(),
  language: z.string().nullable(),
  captured_at: datetime(),
  sentence: z.string().openapi({ description: "The sentence of the sample it is in" }),
}).openapi("IssueOccurrence");

export const Pattern = z.object({
  key: z.string().openapi({ description: "original→fix, lowercased, plain quotes", example: "depend of→depend on" }),
  language: z.string().nullable(),
  category: Category,
  original: z.string(),
  fix: z.string(),
  count: z.number().int(),
  revealed: z.number().int().openapi({ description: "How many times the fix was asked for" }),
  last_seen: datetime(),
  examples: z.array(z.string()).openapi({ description: "Recent sentences it was in" }),
}).openapi("Pattern");

export const Stats = z.object({
  samples: z.number().int(),
  words: z.number().int(),
  issues: z.number().int(),
  issues_per_100_words: z.number(),
  by_category: z.array(z.object({ category: Category, count: z.number().int() })),
  by_language: z.array(z.object({ language: z.string().nullable(), samples: z.number().int(), words: z.number().int(), issues: z.number().int() })),
}).openapi("Stats");

/** A name or a term the writer says is right: the checks leave it alone, in every app. */
export const AddTerm = z.object({
  term: z.string().trim().min(1).max(100).regex(/[\p{L}\p{N}]/u, "a term has a letter or a digit")
    .openapi({ description: "A word, or a few. Found in a text whatever its capitals", example: "Hompp" }),
}).openapi("AddTerm");

export const Term = z.object({ id: z.string().uuid(), term: z.string(), created_at: datetime() }).openapi("Term");

/** The writer says a suggestion is wrong: the signal to find where the checker goes wrong (kept, never shown back). */
export const CreateFeedback = z.object({
  text: z.string().min(1).max(10_000).openapi({ description: "The text that was checked" }),
  issue: Issue.openapi({ description: "The suggestion, as the checker gave it" }),
  kind: z.enum(["wrong", "unhelpful"]).openapi({ description: "wrong: the text was right, or the fix is wrong; unhelpful: the hint or the explanation doesn't help" }),
  note: z.string().max(1000).nullish().openapi({ description: "What the writer said, if anything" }),
  language: Language.nullish(),
  app: z.string().max(200).nullish(),
  model: z.string().max(200).nullish().openapi({ description: "The model that made the suggestion (the check's `model`)" }),
}).openapi("CreateFeedback");

export const Feedback = z.object({ id: z.string().uuid(), created_at: z.string().datetime({ offset: true }) }).openapi("Feedback");
