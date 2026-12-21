// Email the identity provider sends (only the password-reset link, for now), through Resend's API (RESEND_API_KEY).
// Without a key nothing leaves the server, and nothing is sent: a production server fails the request (a reset link
// is a password, it never goes to a log); a dev one prints it; a test one (MAIL_OUTBOX=1) keeps it in memory for the
// internal port (`/internal/outbox`), where the e2e tests read it.
const KEY = process.env.RESEND_API_KEY ?? "";
const OUTBOX = process.env.MAIL_OUTBOX === "1";
const FROM = process.env.MAIL_FROM ?? "InMargin <no-reply@inmargin.dev>";
const API = process.env.RESEND_API ?? "https://api.resend.com";

/** Plain paragraphs; one that is a URL becomes a link in the HTML part. */
export type Mail = { to: string; subject: string; paragraphs: string[] };

const esc = (s: string) => s.replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]!);
const html = (ps: string[]) => ps.map((p) => `<p>${/^https?:\/\/\S+$/.test(p) ? `<a href="${esc(p)}">${esc(p)}</a>` : esc(p)}</p>`).join("\n");

/** The last emails not sent, newest last, on a test server. */
const outbox: { to: string; subject: string; text: string; at: string }[] = [];

export async function sendMail(m: Mail) {
  const text = m.paragraphs.join("\n\n");
  if (OUTBOX) {
    outbox.push({ to: m.to, subject: m.subject, text, at: new Date().toISOString() });
    outbox.splice(0, outbox.length - 100);
    return;
  }
  if (!KEY) {
    if (process.env.NODE_ENV === "production") throw new Error("mail: RESEND_API_KEY is not set, nothing can be sent");
    console.log(`mail (not sent, no RESEND_API_KEY) to ${m.to}: ${m.subject}\n${text}`);
    return;
  }
  const res = await fetch(`${API}/emails`, {
    method: "POST",
    headers: { authorization: `Bearer ${KEY}`, "content-type": "application/json" },
    body: JSON.stringify({ from: FROM, to: [m.to], subject: m.subject, text, html: html(m.paragraphs) }),
  });
  if (!res.ok) throw new Error(`mail to ${m.to}: ${res.status} ${await res.text().catch(() => "")}`);
}

/** The emails kept for one address, newest first. */
export const outboxFor = (to: string) => outbox.filter((m) => m.to.toLowerCase() === to.toLowerCase()).reverse();
