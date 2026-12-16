// The TypeScript client of the inmargin API: a typed method per operation (src/client.ts, generated from openapi.json).
// A method returns the result itself and throws an InmarginError when the API says no.
//   const inmargin = createClient({ baseUrl, token: async () => accessToken });
//   const { issues } = await inmargin.check({ text: "It will depend of the review." });
import { caller } from "./call";
import { operationsOf } from "./client";
import type { components, operations, paths } from "./schema";

export type { components, operations, paths };
export type Schemas = components["schemas"];
export type Issue = Schemas["Issue"];
export type SampleIssue = Schemas["SampleIssue"];
export type Sample = Schemas["Sample"];
export type Pattern = Schemas["Pattern"];
export type CheckResult = Schemas["CheckResult"];
export { InmarginError } from "./call";
export { issueText, marked } from "./text";

export type Options = {
  baseUrl: string;
  /** An access token, or a function returning a valid one, called before every request (refresh there). */
  token: string | (() => Promise<string> | string);
  fetch?: typeof fetch;
};

export function createClient(opts: Options) {
  const token = typeof opts.token === "string" ? () => opts.token as string : opts.token;
  return operationsOf(caller(opts.baseUrl.replace(/\/$/, ""), token, opts.fetch));
}
export type Client = ReturnType<typeof createClient>;
