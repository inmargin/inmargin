import { expect, test } from "bun:test";
import { cleanTerm, keepTerms, sparing, termKey, termsIn } from "./dictionary";
import { check, rewrite, rewriteSystem, system } from "./index";
import type { IssueT } from "./locate";

const issue = (text: string, original: string, fix: string): IssueT => {
  const start = text.indexOf(original);
  return { start, end: start + original.length, original, fix, category: "spelling", severity: "error", hint: "h", explanation: "e" };
};
const fixed = (text: string, original: string, fix: string, ...terms: string[]) => sparing(text, issue(text, original, fix), terms)?.fix ?? null;

test("only what changes a term is dropped", () => {
  const t = "The hompp depend of the review";
  expect(fixed(t, "hompp", "homepage", "hompp")).toBeNull();
  expect(fixed(t, "hompp", "Hompp", "hompp")).toBeNull();
  expect(fixed(t, "hompp depend of", "hompp depend on", "hompp")).toBe("hompp depend on");
  expect(fixed(t, "hompp depend of", "Hompp depend on", "hompp")).toBe("hompp depend on");
  expect(fixed(t, "hompp depend of", "homepage depends on", "hompp")).toBeNull();
  expect(fixed(t, "depend of", "depend on", "hompp")).toBe("depend on");
  expect(fixed(t, "hompp", "homepage")).toBe("homepage");
});

test("a term is whole words: accents, symbols, quotes, several words", () => {
  expect(termsIn("O Fechô RH e o C++ da D’Or, não o homppland", ["fechô rh", "C++", "D'Or", "hompp", "RH"])).toEqual(["fechô rh", "C++", "D'Or", "RH"]);
  // A fix inside a longer term changes it too.
  expect(fixed("Ask the credit desk now", "credit", "Credit", "credit desk")).toBeNull();
  // The same letters in another word are not the term.
  expect(fixed("two homppes here", "homppes", "homes", "hompp")).toBe("homes");
});

test("the same term whatever its spaces, capitals and quotes", () => {
  expect(cleanTerm("  Credit \n Desk ")).toBe("Credit Desk");
  expect(termKey("D’Or")).toBe(termKey("d'or"));
});

test("a version keeps the terms as written, or says which it lost", () => {
  expect(keepTerms("Hompp depends on it.", "hompp depend of it", ["hompp"])).toEqual({ text: "hompp depends on it.", lost: [] });
  expect(keepTerms("The homepage depends on it.", "hompp depend of it", ["hompp"]).lost).toEqual(["hompp"]);
});

test("the prompt has the text's terms only: it doesn't grow with the dictionary", () => {
  const text = "The hompp will depend of the review";
  const many = Array.from({ length: 5000 }, (_, n) => `term${n}`);
  for (const ask of [(d: string[]) => system({ text, dictionary: d }), (d: string[]) => rewriteSystem({ text, tone: "formal", dictionary: d })]) {
    expect(ask(many)).toBe(ask([]));
    expect(ask([...many, "hompp"])).toBe(ask(["hompp"]));
    expect(ask(["hompp"])).toContain('"hompp"');
    expect(ask(["hompp"])).not.toMatch(/\{\{/);
  }
});

test("a check and a rewrite leave the dictionary's terms alone", async () => {
  const text = "The hompp will depend of the review";
  const without = await check({ text });
  expect(without.issues.map((i) => i.original)).toEqual(["hompp", "depend of"]);
  expect(without.rewrite).toBe("The homepage will depend on the review");
  const r = await check({ text, dictionary: ["Hompp"] });
  expect(r.issues.map((i) => i.original)).toEqual(["depend of"]);
  expect(r.rewrite).toBe("The hompp will depend on the review");
  expect((await rewrite({ text, tone: "formal", dictionary: ["Hompp"] })).text).toContain("hompp");
});
