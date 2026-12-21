// Email the identity provider sends (only the password-reset link, for now). Through Resend's API when RESEND_API_KEY is
// set; without it, nothing leaves the server: the email is printed to the log and kept in memory, where the internal port
// hands it to tests (`/internal/outbox`), so a server with no mail account still lets its admin read a reset link.
const KEY = process.env.RESEND_API_KEY ?? "";
const FROM = process.env.MAIL_FROM ?? "InMargin <no-reply@inmargin.dev>";
const API = process.env.RESEND_API ?? "https://api.resend.com";

/** Plain paragraphs; one that is a URL becomes a link in the HTML part. */
export type Mail = { to: string; subject: string; paragraphs: string[] };

const esc = (s: string) => s.replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]!);
const html = (ps: string[]) => ps.map((p) => `<p>${/^https?:\/\/\S+$/.test(p) ? `<a href="${esc(p)}">${esc(p)}</a>` : esc(p)}</p>`).join("\n");

/** The last emails not sent, newest last, when there is no mail account. */
const outbox: { to: string; subject: string; text: string; at: string }[] = [];

export async function sendMail(m: Mail) {
  const text = m.paragraphs.join("\n\n");
  if (!KEY) {
    console.log(`mail (not sent, no RESEND_API_KEY) to ${m.to}: ${m.subject}\n${text}`);
    outbox.push({ to: m.to, subject: m.subject, text, at: new Date().toISOString() });
    outbox.splice(0, outbox.length - 100);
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
