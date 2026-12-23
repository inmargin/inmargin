import { expect, test } from "bun:test";
import { locate, patternKey, sentenceAt } from "./locate";

const base = { fix: "x", category: "grammar" as const, severity: "error" as const, hint: "h", explanation: "e" };

test("finds the quoted span, by occurrence, in UTF-16 units", () => {
  const text = "😀 it depends of you, it depends of me";
  const [a] = locate(text, [{ ...base, original: "depends of", occurrence: 2 }]);
  expect(text.slice(a!.start, a!.end)).toBe("depends of");
  expect(a!.start).toBe(text.lastIndexOf("depends of"));
});

test("ignores case, drops missing, no-op and overlapping quotes", () => {
  const text = "I'm Agree with you";
  const out = locate(text, [
    { ...base, original: "i'm agree", fix: "I agree" },
    { ...base, original: "agree with", fix: "agree on" },
    { ...base, original: "nowhere", fix: "x" },
    { ...base, original: "you", fix: "you" },
  ]);
  expect(out.map((o) => o.original)).toEqual(["I'm Agree"]);
});

test("pattern keys and sentences", () => {
  expect(patternKey({ original: "Depend  of", fix: "depend on" })).toBe("depend of→depend on");
  expect(patternKey({ original: "I’m agree", fix: "I agree" })).toBe(patternKey({ original: "I'm agree", fix: "I agree" }));
  // a spelling slip is the word, whatever span was quoted; other kinds keep their context
  expect(patternKey({ original: "on porpuse", fix: "on purpose", category: "spelling" })).toBe("porpuse→purpose");
  expect(patternKey({ original: "porpuse", fix: "purpose", category: "spelling" })).toBe("porpuse→purpose");
  expect(patternKey({ original: "depend of", fix: "depend on", category: "preposition" })).toBe("depend of→depend on");
  const t = "Hi team. It will depend of the deploy. Thanks!";
  const s = t.indexOf("depend of");
  expect(sentenceAt(t, s, s + 9)).toBe("It will depend of the deploy.");
});

test("smart quotes typed on a Mac match a model's plain ones", () => {
  const text = "Hi team, I’m agree with the plan";
  const [a] = locate(text, [{ ...base, original: "I'm agree", fix: "I agree" }]);
  expect(a!.original).toBe("I’m agree");
  expect(text.slice(a!.start, a!.end)).toBe("I’m agree");
});

test("a whole sentence quoted for a grammar mistake is dropped; for tone it is kept", () => {
  const text = "It depends of the budget and the timeline, I'm agree.";
  expect(locate(text, [{ ...base, original: text, fix: "x" }])).toEqual([]);
  expect(locate(text, [{ ...base, category: "tone", original: text, fix: "x" }]).length).toBe(1);
});

test("a field's label in `fix` is not a fix", () => {
  expect(locate("send teh doc", [{ ...base, category: "spelling", original: "teh", fix: "error" }])).toEqual([]);
});

test("a quoted word is found as a word, not inside another", () => {
  const text = "This is the second draft and i erased!";
  const [a] = locate(text, [{ ...base, category: "grammar", original: "i", fix: "I" }]);
  expect(a!.start).toBe(text.indexOf(" i ") + 1);
  const [b] = locate("it is in this list", [{ ...base, original: "is", fix: "was", occurrence: 1 }]);
  expect(b!.start).toBe(3);
});

test("the same mistake told twice is two places; a misspelled word is marked wherever it is", () => {
  const text = "it depends of you and teh other depends of teh plan";
  const twice = { ...base, original: "depends of", fix: "depends on", occurrence: 1 };
  expect(locate(text, [twice, twice]).map((i) => i.start)).toEqual([3, 32]);
  expect(locate(text, [twice]).length).toBe(1);
  const is = { ...base, original: "is", fix: "was", occurrence: 1 };
  expect(locate("it is in this list", [is, is]).length).toBe(1);   // not inside "this"
  expect(locate(text, [{ ...base, category: "spelling", original: "teh", fix: "the" }]).map((i) => i.start)).toEqual([22, 43]);
  expect(locate("Teh tehran teh", [{ ...base, category: "spelling", original: "teh", fix: "the" }]).map((i) => i.start)).toEqual([11]);
});
