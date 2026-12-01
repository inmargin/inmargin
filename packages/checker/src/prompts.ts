// The prompts are text files (prompts/*.md), not code: a self-hosted server changes them with PROMPTS_DIR, a folder
// whose files replace the shipped ones by name. Read once, at the first use.
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const SHIPPED = new URL("../prompts/", import.meta.url).pathname;
const loaded = new Map<string, string>();

/** The prompt file `name` (without .md): PROMPTS_DIR's when it has one, else the shipped one. */
export function prompt(name: string): string {
  let text = loaded.get(name);
  if (text === undefined) {
    const own = process.env.PROMPTS_DIR ? join(process.env.PROMPTS_DIR, `${name}.md`) : null;
    text = readFileSync(own && existsSync(own) ? own : join(SHIPPED, `${name}.md`), "utf8").trim();
    loaded.set(name, text);
  }
  return text;
}

export type Values = Record<string, string | boolean | null | undefined>;

/** Fills a template: {{name}} is a value; {{#name}}…{{/name}} is kept when it has one, {{^name}}…{{/name}} when not.
 * Blank lines a dropped section leaves behind are squeezed to one. */
export function render(template: string, values: Values): string {
  const has = (k: string) => values[k] !== undefined && values[k] !== null && values[k] !== false && values[k] !== "";
  let out = template.replace(/\{\{([#^])(\w+)\}\}([\s\S]*?)\{\{\/\2\}\}/g, (_, kind: string, k: string, body: string) =>
    (kind === "#") === has(k) ? body : "");
  out = out.replace(/\{\{(\w+)\}\}/g, (_, k: string) => (has(k) ? String(values[k]) : ""));
  return out.replace(/\n{3,}/g, "\n\n").trim();
}

/** For tests: forget what was read, so PROMPTS_DIR is read again. */
export const forgetPrompts = () => loaded.clear();
