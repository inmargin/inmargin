// Email the identity provider sends (only the password-reset link, for now), through Cloudflare Email Sending
// (CLOUDFLARE_API_TOKEN + CLOUDFLARE_ACCOUNT_ID, sender EMAIL_FROM on a domain onboarded there).
// Without them nothing leaves the server: a production server fails the request (a reset link is a password, it never
// goes to a log); a dev one prints it; a test one (MAIL_OUTBOX=1) keeps it in memory for the internal port
// (`/internal/outbox`), where the e2e tests read it.
const TOKEN = process.env.CLOUDFLARE_API_TOKEN ?? "";
const ACCOUNT = process.env.CLOUDFLARE_ACCOUNT_ID ?? "";
const FROM = process.env.EMAIL_FROM ?? "InMargin <noreply@send.inmargin.dev>";
const OUTBOX = process.env.MAIL_OUTBOX === "1";

/** Plain-text paragraphs. */
export type Mail = { to: string; subject: string; paragraphs: string[] };

/** The last emails not sent, newest last, on a test server. */
const outbox: { to: string; subject: string; text: string; at: string }[] = [];

export async function sendMail(m: Mail) {
  const text = m.paragraphs.join("\n\n");
  if (OUTBOX) {
    outbox.push({ to: m.to, subject: m.subject, text, at: new Date().toISOString() });
    outbox.splice(0, outbox.length - 100);
    return;
  }
  if (!TOKEN || !ACCOUNT) {
    if (process.env.NODE_ENV === "production") throw new Error("mail: CLOUDFLARE_API_TOKEN and CLOUDFLARE_ACCOUNT_ID are not set, nothing can be sent");
    console.log(`mail (not sent, no CLOUDFLARE_API_TOKEN) to ${m.to}: ${m.subject}\n${text}`);
    return;
  }
  const res = await fetch(`https://api.cloudflare.com/client/v4/accounts/${encodeURIComponent(ACCOUNT)}/email/sending/send`, {
    method: "POST",
    headers: { authorization: `Bearer ${TOKEN}`, "content-type": "application/json" },
    body: JSON.stringify({ to: m.to, from: FROM, subject: m.subject, text }),
  });
  const body = (await res.json().catch(() => ({}))) as { success?: boolean; errors?: { message?: string }[] };
  if (!res.ok || !body.success) throw new Error(`mail to ${m.to}: cloudflare ${res.status} ${body.errors?.[0]?.message ?? "failed"}`);
}

/** The emails kept for one address, newest first. */
export const outboxFor = (to: string) => outbox.filter((m) => m.to.toLowerCase() === to.toLowerCase()).reverse();
