// A language model behind any OpenAI-compatible chat API (OpenRouter, a self-hosted server, OpenAI, …):
// LLM_BASE_URL, LLM_API_KEY and LLM_MODEL. LLM_PROVIDER=fake answers from fixed rules (fake.ts): tests and offline dev.
const BASE_URL = process.env.LLM_BASE_URL ?? "https://openrouter.ai/api/v1";
const API_KEY = process.env.LLM_API_KEY ?? "";
/** LLM_MODEL: one model, or several comma-separated (on OpenRouter the next ones are fallbacks when the first fails).
 * Default: gemini-3.6-flash (every case of scripts/eval-check.ts, steady across runs, ≈2 s), then deepseek-v4.1-flash
 * (≈1.3 s, cheaper, misses more). gemini-3.5-flash-lite is faster (≈0.9 s) but misses mistakes in longer messages. */
const MODELS = (process.env.LLM_MODEL || "google/gemini-3.6-flash,deepseek/deepseek-v4.1-flash").split(",").map((m) => m.trim()).filter(Boolean);
export const MODEL = MODELS[0]!;
const REASONING = process.env.LLM_REASONING || "off";
/** The model refused to answer without reasoning (learned once). */
let thinks = false;
export const FAKE = process.env.LLM_PROVIDER === "fake";
export const enabled = FAKE || API_KEY !== "";

/** A JSON Schema the answer must follow (strict: every property required, no others). */
export type Schema = { name: string; schema: Record<string, unknown> };

export class LlmError extends Error {}

/** Asks the model and returns its answer as the schema's JSON. */
export async function ask<T>(system: string, user: string, schema: Schema, timeoutMs = 20_000): Promise<T> {
  try {
    return await askModel<T>(MODEL, system, user, schema, timeoutMs);
  } catch (e) {
    // A slow provider is not an error to OpenRouter's fallbacks: on a timeout, the next model once.
    if (MODELS.length > 1 && e instanceof LlmError && /timed out|timeout/i.test(e.message)) {
      return askModel<T>(MODELS[1]!, system, user, schema, timeoutMs);
    }
    throw e;
  }
}

async function askModel<T>(model: string, system: string, user: string, schema: Schema, timeoutMs: number): Promise<T> {
  if (!API_KEY) throw new LlmError("no language model is configured (LLM_API_KEY)");
  const body: Record<string, unknown> = {
    model,
    ...(MODELS.length > 1 && model === MODEL && new URL(BASE_URL).hostname === "openrouter.ai" ? { models: MODELS } : {}),
    temperature: 0,
    // A check is on the typing path: no long thinking. LLM_REASONING=low|medium|high to allow some.
    reasoning: REASONING === "off" && !thinks ? { enabled: false } : { effort: REASONING === "off" ? "low" : REASONING },
    messages: [{ role: "system", content: system }, { role: "user", content: user }],
    response_format: { type: "json_schema", json_schema: { name: schema.name, strict: true, schema: schema.schema } },
  };
  // What people write at work: on OpenRouter, only providers that don't keep or train on it.
  if (new URL(BASE_URL).hostname === "openrouter.ai") body.provider = { data_collection: "deny", require_parameters: true, sort: "latency" };
  let out: { choices: { message: { content: string }; finish_reason: string }[] };
  try {
    const res = await fetch(`${BASE_URL}/chat/completions`, {
      method: "POST",
      headers: { authorization: `Bearer ${API_KEY}`, "content-type": "application/json" },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(timeoutMs),
    });
    if (!res.ok) {
      const msg = (await res.text()).slice(0, 300);
      // Some models always think: ask them for the least.
      if (res.status === 400 && /reasoning is mandatory/i.test(msg) && !thinks) {
        thinks = true;
        return askModel<T>(model, system, user, schema, timeoutMs);
      }
      throw new LlmError(`${model}: ${res.status} ${msg}`);
    }
    out = await res.json();
  } catch (e) {
    throw e instanceof LlmError ? e : new LlmError(`${model}: ${(e as Error).message}`);
  }
  const choice = out.choices[0];
  if (!choice || !["stop", "STOP"].includes(choice.finish_reason)) throw new LlmError(`${model}: stopped with ${choice?.finish_reason}`);
  const text = choice.message.content.replace(/^```(?:json)?\s*|\s*```$/g, "");
  try {
    return JSON.parse(text) as T;
  } catch {
    throw new LlmError(`${model}: not JSON`);
  }
}
