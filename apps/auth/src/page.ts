// The identity provider's pages: server-rendered, in the person's language and the design of the web app. One small
// script (showing a password), and nothing from another server.
import { detect, isLocale, translator, type Key, type Locale, type Vars } from "@inmargin/i18n";
import { mark, TILE } from "@inmargin/ui/mark";

const text = (path: string) => Bun.file(new URL(import.meta.resolve(path))).text();
const CSS = `${await text("@inmargin/ui/tokens.css")}${await text("@inmargin/ui/components.css")}
@font-face { font-family: "Instrument Sans"; src: url("/font.woff2") format("woff2"); font-weight: 400 700; font-display: swap; }
body { margin: 0; min-height: 100vh; display: grid; place-items: center; padding: 28px 16px; background: var(--bg); color: var(--text); font: 15px/1.5 var(--sans); }
main { width: 100%; max-width: 360px; } .logo { font-size: 20px; margin-bottom: 28px; } h1 { font-size: 27px; line-height: 1.15; letter-spacing: -.025em; font-weight: 600; margin: 0 0 20px; } p { margin: 0 0 10px; } a { color: inherit; text-underline-offset: 3px; }
form { display: grid; gap: 14px; } label { display: grid; gap: 5px; font-size: 14px; font-weight: 500; } .field { min-height: 44px; font-size: 16px; } .btn { min-height: 44px; font-size: 15px; } .after { margin-top: 20px; }
.pw { position: relative; } .pw .field { padding-right: 84px; } .reveal { position: absolute; right: 5px; bottom: 5px; min-height: 34px; font-size: 14px; }
.error { background: var(--red-soft); color: var(--red); border-radius: var(--r2); padding: 10px 13px; margin-bottom: 16px; }
.group label { display: flex; align-items: center; gap: 10px; padding: 12px 14px; cursor: pointer; } .group label + label, .perms li + li { border-top: 1px solid var(--line); }
.perms { list-style: none; margin: 12px 0 20px; padding: 0 14px; border: 1px solid var(--line); border-radius: var(--r3); background: var(--surface); } .perms li { padding: 10px 0; } .two { grid-template-columns: 1fr 1fr; gap: 8px; margin-bottom: 14px; }
`;
const ICON = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">${TILE}</svg>`)}`;
export const FONT = Bun.file(new URL(import.meta.resolve("@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2")));
export const esc = (s: string) => s.replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[ch]!);

/** The language picked in the web app (its cookie, on the shared domain), else the browser's. */
export function localeOf(headers: { cookie?: string; accept?: string }): Locale {
  const picked = headers.cookie?.match(/(?:^|;\s*)inmargin_lang=(\w+)/)?.[1];
  return isLocale(picked) ? picked : detect(headers.accept);
}

/** What went wrong, by the code it came with. Never the text in the address: that can say anything. */
const ERRORS: Record<string, Key> = { INVALID_EMAIL_OR_PASSWORD: "a_e_wrong", USER_ALREADY_EXISTS: "a_e_exists", USER_ALREADY_EXISTS_USE_ANOTHER_EMAIL: "a_e_exists", SIGNUPS_CLOSED: "a_e_closed", PASSWORD_TOO_SHORT: "a_e_short" };

/** The show/hide button of a password field. It hides it again on submit, so a password manager still sees a password. */
const REVEAL = `<script>
for (const b of document.querySelectorAll(".reveal")) {
  const input = b.parentElement.querySelector("input"), set = (shown) => {
    input.type = shown ? "text" : "password"; b.textContent = shown ? b.dataset.hide : b.dataset.show; b.setAttribute("aria-pressed", shown);
  };
  b.hidden = false;
  b.onclick = () => { set(input.type === "password"); input.focus(); };
  input.form.addEventListener("submit", () => set(false));
}
</script>`;

export function page(locale: Locale, title: Key, body: string, error?: string) {
  const { t, tag } = translator(locale);
  return `<!doctype html>
<html lang="${tag}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex"><meta name="referrer" content="no-referrer"><meta name="color-scheme" content="light dark">
<title>${esc(t(title))} · InMargin</title><link rel="icon" href="${ICON}"><style>${CSS}</style></head>
<body><main><div class="logo">${mark()}InMargin</div><h1>${esc(t(title))}</h1>
${error ? `<p class="error" role="alert">${esc(t(ERRORS[error] ?? "err_generic"))}</p>` : ""}${body}</main>${REVEAL}</body></html>`;
}

/** A text with its <b> kept and its values escaped. */
export const rich = (locale: Locale, key: Key, vars: Vars) => translator(locale).t(key, Object.fromEntries(Object.entries(vars).map(([k, v]) => [k, esc(String(v))])));
