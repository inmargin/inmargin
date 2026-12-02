import { expect, test } from "bun:test";
import { issueRecords, pointsAt } from "./records";

const base = { category: "grammar" as const, severity: "error" as const, hint: "h", explanation: "e" };
const s = { workspaceId: "w", id: "00000000-0000-0000-0000-000000000001", text: "I'm agree 😀 here", capturedAt: new Date(0), language: "en" };

test("offsets are UTF-16 and must point at the original, or at the fix once accepted", () => {
  expect(pointsAt(s.text, { ...base, start: 0, end: 9, original: "I'm agree", fix: "I agree" })).toBe(true);
  expect(pointsAt("I agree", { ...base, start: 0, end: 7, original: "I'm agree", fix: "I agree", action: "accepted" })).toBe(true);
  expect(pointsAt(s.text, { ...base, start: 13, end: 17, original: "here", fix: "there" })).toBe(true);   // after a surrogate pair
  expect(pointsAt(s.text, { ...base, start: 12, end: 16, original: "here", fix: "there" })).toBe(false);
  expect(pointsAt(s.text, { ...base, start: 5, end: 5, original: "", fix: "x" })).toBe(false);
  expect(pointsAt(s.text, { ...base, start: 15, end: 99, original: "re", fix: "x" })).toBe(false);
});

test("records keep the sample's workspace, time and language, and each issue's action and pattern", () => {
  const [r, ...rest] = issueRecords(s, [{ ...base, start: 0, end: 9, original: "I'm agree", fix: "I agree", action: "revealed" }, { ...base, start: 0, end: 2, original: "no", fix: "x" }]);
  expect(rest).toHaveLength(0);
  expect(r).toMatchObject({ workspaceId: "w", sampleId: s.id, action: "revealed", language: "en", capturedAt: s.capturedAt });
  expect(r!.patternKey.length).toBeGreaterThan(0);
});
