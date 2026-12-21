// Small helpers every page uses.
import type { Key, Translator } from "@inmargin/i18n";
import { useEffect, useState } from "react";
import { link } from "./router";

export const categoryName = ({ t }: Translator, category: string) => t((`c_${category}`) as Key) ?? t("c_other");
export const soft = (severity?: string) => (severity === "suggestion" ? " soft" : "");
export const ACTION: Record<string, Key> = { revealed: "p_revealed", accepted: "p_accepted", dismissed: "p_dismissed" };

const APPS: Record<string, string> = {
  "com.tinyspeck.slackmacgap": "Slack", "com.apple.mail": "Mail", "com.google.Chrome": "Chrome", "com.apple.Safari": "Safari", "net.whatsapp.WhatsApp": "WhatsApp",
  "com.apple.MobileSMS": "Messages", "com.apple.Notes": "Notes", "com.microsoft.teams2": "Teams", "com.microsoft.Outlook": "Outlook",
  "notion.id": "Notion", "com.linear": "Linear", "com.hnc.Discord": "Discord", "org.mozilla.firefox": "Firefox", "company.thebrowser.Browser": "Arc",
  "dev.inmargin.lab": "Lab",
};
/** An app's id as a person names it: com.tinyspeck.slackmacgap → Slack, slack.exe → Slack; unknown ids by their last part. */
export const appName = (app: string | null | undefined) => (app ? APPS[app] ?? app.replace(/\.exe$/i, "").split(".").pop()!.replace(/^./, (c) => c.toUpperCase()) : null);
export const when = ({ t, time }: Translator, at: string, app?: string | null) => { const a = appName(app); return a ? t("p_in_app", { time: time(at), app: a }) : time(at); };

/** Asks when `key` changes; an answer to an earlier question is dropped. */
export function useLoad<T>(ask: () => Promise<T>, key: string) {
  const [got, set] = useState<{ key: string; data?: T; error?: string } | null>(null);
  useEffect(() => {
    let live = true;
    ask().then((data) => live && set({ key, data }), (e: Error) => live && set({ key, error: e.message }));
    return () => { live = false; };
  }, [key]);
  return got?.key === key ? got : {} as { data?: T; error?: string };
}

/** Pages of a list, newest first. */
export function usePages<T>(ask: (cursor?: string) => Promise<{ items: T[]; next: string | null }>, key: string) {
  const [state, set] = useState<{ key: string; items: T[]; next: string | null; error?: string } | null>(null);
  const load = (cursor?: string) => {
    if (cursor) set((s) => s && { ...s, next: null });   // a second click must not ask for the same page
    return ask(cursor).then((r) => set((s) => ({ key, items: cursor && s?.key === key ? [...s.items, ...r.items] : r.items, next: r.next })),
      (e: Error) => set((s) => ({ key, items: cursor && s?.key === key ? s.items : [], next: cursor ?? null, error: e.message })));
  };
  useEffect(() => { load(); }, [key]);
  const now = state?.key === key ? state : null;
  return { items: now?.items ?? null, next: now?.next ?? null, error: now?.error, more: () => now?.next && load(now.next), drop: (gone: (x: T) => boolean) => set((s) => s && { ...s, items: s.items.filter((x) => !gone(x)) }) };
}

export const More = ({ to, children }: { to: string; children: string }) => <a className="more" {...link(to)}>{children} →</a>;

/** What counts as coming back: a plain mistake, on two different days (twice in one message, or a test, isn't a habit). */
export const REPEATED = { min_count: 2, min_days: 2, severity: "error" } as const;
