// Every route of the API. apps/api implements them; nothing else is served under /v1.
import { createRoute, z } from "@hono/zod-openapi";
import {
  AddTerm, Category, CheckRequest, CheckResult, CreateFeedback, CreateSample, Feedback, ErrorBody, IssueOccurrence, Me, Page, Pattern, ReplyRequest, ReplyResult, RewriteRequest, RewriteResult, Sample, Stats, Term,
} from "./schemas";
import type { Scope } from "./scopes";

const json = <T extends z.ZodTypeAny>(schema: T, description: string) => ({ content: { "application/json": { schema } }, description });
const errors = { 401: json(ErrorBody, "Missing or invalid token"), 403: json(ErrorBody, "Token lacks a required scope") };
const notFound = { 404: json(ErrorBody, "Not found in this workspace") };
const unavailable = { 503: json(ErrorBody, "No language model is configured, or it failed") };
const quota = { 429: json(ErrorBody, "Today's checks are used up (the server's CHECK_DAILY_LIMIT); they come back at midnight UTC") };
const body = <T extends z.ZodTypeAny>(schema: T) => ({ body: { content: { "application/json": { schema } }, required: true } });
/** Scopes a route requires, read by the API's auth middleware. */
const needs = (...scopes: Scope[]) => ({ security: [{ oauth2: scopes }], "x-scopes": scopes });
const lang = { language: z.string().min(2).max(16).optional().openapi({ description: "Only text in this language (ISO 639-1)", example: "pt" }) };
const range = {
  from: z.string().datetime({ offset: true }).optional().openapi({ description: "Captured at or after" }),
  to: z.string().datetime({ offset: true }).optional().openapi({ description: "Captured before" }),
};

export const getMe = createRoute({
  method: "get", path: "/v1/me", operationId: "getMe", tags: ["identity"],
  summary: "Who the token is", ...needs(),
  responses: { 200: json(Me, "The token's subject, workspace and scopes"), ...errors },
});

export const check = createRoute({
  method: "post", path: "/v1/check", operationId: "check", tags: ["writing"],
  summary: "Find mistakes in a text", description: "Nothing is stored. Each issue has a hint that does not give the answer, and the fix.",
  ...needs("check"),
  request: body(CheckRequest),
  responses: { 200: json(CheckResult, "The issues, in text order"), ...errors, ...quota, ...unavailable },
});

export const rewrite = createRoute({
  method: "post", path: "/v1/rewrite", operationId: "rewrite", tags: ["writing"],
  summary: "Rewrite a text in a tone", description: "Nothing is stored; send the result as a sample (source rewrite) if it is used.",
  ...needs("check"),
  request: body(RewriteRequest),
  responses: { 200: json(RewriteResult, "The rewritten text"), ...errors, ...quota, ...unavailable },
});

export const reply = createRoute({
  method: "post", path: "/v1/reply", operationId: "reply", tags: ["writing"],
  summary: "Draft an answer to a conversation", description: "Nothing is stored, and nothing is sent: the writer decides. With the memory:read scope it is written to sound like the writer's own texts.",
  ...needs("check"),
  request: body(ReplyRequest),
  responses: { 200: json(ReplyResult, "One or more answers to choose from"), ...errors, ...quota, ...unavailable },
});

export const createFeedback = createRoute({
  method: "post", path: "/v1/feedback", operationId: "createFeedback", tags: ["writing"],
  summary: "Say a suggestion is wrong", description: "Kept as a signal to improve the checker; the client drops the issue.",
  ...needs("check"),
  request: body(CreateFeedback),
  responses: { 200: json(Feedback, "Kept"), ...errors },
});

export const listDictionary = createRoute({
  method: "get", path: "/v1/dictionary", operationId: "listDictionary", tags: ["writing"],
  summary: "The writer's dictionary, in alphabetical order", description: "Names and terms no check flags and no rewrite changes, in any language.",
  ...needs("memory:read"),
  responses: { 200: json(z.object({ items: z.array(Term) }), "Every term"), ...errors },
});

export const addDictionary = createRoute({
  method: "post", path: "/v1/dictionary", operationId: "addDictionary", tags: ["writing"],
  summary: "Add a term to the dictionary", description: "Idempotent: a term already there, whatever its capitals, is answered as it is.",
  ...needs("memory:write"),
  request: body(AddTerm),
  responses: { 200: json(Term, "The term"), ...errors },
});

export const deleteDictionary = createRoute({
  method: "delete", path: "/v1/dictionary/{id}", operationId: "deleteDictionary", tags: ["writing"],
  summary: "Remove a term from the dictionary", description: "It is checked again from then on.", ...needs("memory:write"),
  request: { params: z.object({ id: z.string().uuid() }) },
  responses: { 204: { description: "Removed" }, ...errors, ...notFound },
});

export const createSample = createRoute({
  method: "post", path: "/v1/samples", operationId: "createSample", tags: ["memory"],
  summary: "Remember a text that was sent", description: "Idempotent by `id`. Sent without issues, the server checks it in the background.",
  ...needs("memory:write"),
  request: body(CreateSample),
  responses: { 200: json(Sample, "The sample"), ...errors },
});

export const listSamples = createRoute({
  method: "get", path: "/v1/samples", operationId: "listSamples", tags: ["memory"],
  summary: "What was written, newest first", ...needs("memory:read"),
  request: {
    query: z.object({
      limit: z.coerce.number().int().min(1).max(200).default(50),
      cursor: z.string().optional().openapi({ description: "`next` from the previous page" }),
      q: z.string().trim().min(1).max(200).optional().openapi({ description: "Only samples containing these words" }),
      ...lang,
      ...range,
    }),
  },
  responses: { 200: json(Page(Sample), "A page of samples"), ...errors },
});

export const getSample = createRoute({
  method: "get", path: "/v1/samples/{id}", operationId: "getSample", tags: ["memory"],
  summary: "A sample with its issues", ...needs("memory:read"),
  request: { params: z.object({ id: z.string().uuid() }) },
  responses: { 200: json(Sample, "The sample"), ...errors, ...notFound },
});

export const deleteSample = createRoute({
  method: "delete", path: "/v1/samples/{id}", operationId: "deleteSample", tags: ["memory"],
  summary: "Forget a sample", ...needs("memory:write"),
  request: { params: z.object({ id: z.string().uuid() }) },
  responses: { 204: { description: "Forgotten" }, ...errors, ...notFound },
});

export const listIssues = createRoute({
  method: "get", path: "/v1/issues", operationId: "listIssues", tags: ["memory"],
  summary: "Mistakes made, newest first", ...needs("memory:read"),
  request: {
    query: z.object({
      limit: z.coerce.number().int().min(1).max(200).default(50),
      cursor: z.string().optional(),
      category: Category.optional(),
      pattern: z.string().max(400).optional().openapi({ description: "Only this pattern's occurrences (Pattern.key)" }),
      ...lang,
      ...range,
    }),
  },
  responses: { 200: json(Page(IssueOccurrence), "A page of issues"), ...errors },
});

export const listPatterns = createRoute({
  method: "get", path: "/v1/patterns", operationId: "listPatterns", tags: ["memory"],
  summary: "Mistakes that repeat, most frequent first", ...needs("memory:read"),
  request: {
    query: z.object({
      limit: z.coerce.number().int().min(1).max(200).default(20),
      category: Category.optional(),
      min_count: z.coerce.number().int().min(1).default(1),
      min_days: z.coerce.number().int().min(1).default(1).openapi({ description: "Seen on at least this many different days (UTC)" }),
      severity: z.enum(["error", "suggestion"]).optional().openapi({ description: "Only mistakes of this severity" }),
      ...lang,
      ...range,
    }),
  },
  responses: { 200: json(z.object({ items: z.array(Pattern) }), "Patterns"), ...errors },
});

export const getStats = createRoute({
  method: "get", path: "/v1/stats", operationId: "getStats", tags: ["memory"],
  summary: "How much was written and how many mistakes, by category", ...needs("memory:read"),
  request: { query: z.object({ ...lang, ...range }) },
  responses: { 200: json(Stats, "Totals"), ...errors },
});
