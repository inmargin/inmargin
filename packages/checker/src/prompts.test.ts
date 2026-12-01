import { afterEach, expect, test } from "bun:test";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { system } from "./index";
import { forgetPrompts, prompt, render } from "./prompts";

afterEach(() => { delete process.env.PROMPTS_DIR; forgetPrompts(); });

test("templates: values, sections kept or dropped", () => {
  const t = "Hi{{#app}} in {{app}}{{/app}}.{{^own}} Not yours.{{/own}}\n\n\n\nBye {{who}}";
  expect(render(t, { app: "Slack", own: false, who: "you" })).toBe("Hi in Slack. Not yours.\n\nBye you");
  expect(render(t, { own: true })).toBe("Hi.\n\nBye");
});

test("one prompt: the first-language part only for text in another language", () => {
  const other = system({ text: "x", language: "en", native_language: "pt-BR" });
  const own = system({ text: "x", language: "pt", native_language: "pt-BR" });
  expect(other).toContain("transfer");
  expect(own).not.toContain("transfer");
  expect(own).toContain("in the text's language");
  expect(other).not.toMatch(/\{\{/);
});

test("PROMPTS_DIR replaces a prompt by name; the others stay shipped", () => {
  const dir = mkdtempSync(join(tmpdir(), "prompts-"));
  writeFileSync(join(dir, "check.md"), "Be strict about {{language}}.");
  process.env.PROMPTS_DIR = dir;
  forgetPrompts();
  expect(system({ text: "x", language: "en" })).toBe("Be strict about en.");
  expect(prompt("rewrite")).toContain("{{tone}}");
});

test("a language's name from the model becomes its code", async () => {
  process.env.LLM_PROVIDER = "fake";
  const { check } = await import("./index");
  const r = await check({ text: "Fazem dois anos que eu trabalho aqui", native_language: "pt-BR" });
  expect(r.language).toBe("pt");
});
