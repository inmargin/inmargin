import { expect, test } from "bun:test";
import { translator } from "@inmargin/i18n";
import { messages } from "./measure";
import { moments, team } from "./team";

const from = new Date("2026-12-20T00:00:00Z"), old = "2026-12-01T00:00:00Z", now = "2026-12-20T10:00:00Z";
const person = (i: number, at = old, source: Record<string, string> | null = null) => ({ id: `user-${i}`, at, source });

test("off without a token, a chat or the internal secret", () => {
  expect(team({ TELEGRAM_BOT_TOKEN: "t" }, {} as never, { authUrl: "", authSecret: "s" })).toBeNull();
  expect(team({ TELEGRAM_BOT_TOKEN: "t", TELEGRAM_CHAT_ID: "1" }, {} as never, null)).toBeNull();
});

test("tells what is new, by number, and nothing from before", () => {
  const all = [...Array.from({ length: 9 }, (_, i) => person(i + 1)), person(10, now, { utm_source: "instagram" })];
  const out = moments(translator("pt"), all, [
    { event: "first_text", id: "user-3", at: old, seen: old },
    { event: "first_text", id: "user-10", at: now, seen: now },
    { event: "first_fix", id: "user-4", at: old, seen: now },
  ], 1003, 990, from);
  expect(out.map((m) => m.text)).toEqual([
    "🎉 Pessoa nova: a nº 10, veio de instagram", "✍️ A pessoa nº 10 guardou o primeiro texto", "✅ A pessoa nº 4 corrigiu o primeiro erro",
    "🏆 10 pessoas no InMargin!", "🏆 1.000 textos no InMargin!",
  ]);
  expect(out.map((m) => m.text).join()).not.toContain("user-");
});

test("what is measured has no one in it: a code, what happened and when", () => {
  const out = messages([person(1, now, { utm_source: "google" })], [{ event: "first_text", id: "user-1", at: now }], [{ id: "user-1", day: "2026-12-20", at: now }]);
  expect(out.map((m) => m.event ?? m.type)).toEqual(["identify", "signup", "first_text", "active_day"]);
  expect(out[1]!.context).toBeUndefined();
  expect(messages([{ ...person(1, now), platform: "windows" }], [], [])[0]!.context).toEqual({ platform: "windows" });
  expect(JSON.stringify(out)).not.toContain("user-1");
  expect(new Set(out.map((m) => m.messageId)).size).toBe(out.length);
});
