// The layout of the identity provider's pages, in InMargin's own look (the web app's): the wordmark in a serif, ruled
// off in red like a notebook's margin, the same ink and pencils.
const FAVICON = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="7" fill="#fbfbfc"/><rect x="8" y="6" width="2.5" height="20" rx="1.25" fill="#d93a49"/><rect x="14" y="10" width="11" height="2.5" rx="1.25" fill="#1f2a44"/><rect x="14" y="16" width="8" height="2.5" rx="1.25" fill="#1f2a44"/><rect x="14" y="22" width="10" height="2.5" rx="1.25" fill="#3b6fe0"/></svg>`)}`;

export const page = (title: string, body: string, error?: string) => `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>${title} · InMargin</title>
<link rel="icon" href="${FAVICON}">
<style>
  :root { color-scheme: light dark; --paper: #fbfbfc; --ink: #1f2a44; --muted: #6b7385; --line: rgba(31,42,68,.14); --field: #fff;
    --rule: rgba(217,58,73,.55); --red: #d93a49; --blue: #3b6fe0; --green: #1f9d6b;
    --serif: ui-serif, "New York", "Iowan Old Style", Georgia, serif; --sans: -apple-system, BlinkMacSystemFont, system-ui, "Segoe UI", sans-serif; }
  @media (prefers-color-scheme: dark) { :root { --paper: #16181d; --ink: #e9ecf2; --muted: #9aa2b2; --line: rgba(255,255,255,.14); --field: #20232a;
    --rule: rgba(255,107,120,.5); --red: #ff6b78; --blue: #6f95ff; --green: #4cd69b; } }
  * { box-sizing: border-box; }
  body { font: 15px/1.5 var(--sans); color: var(--ink); background: var(--paper); display: grid; place-items: center; min-height: 100vh; margin: 0; padding: 24px 16px;
    -webkit-font-smoothing: antialiased; }
  main { width: 100%; max-width: 380px; border-left: 1.5px solid var(--rule); padding: 4px 0 4px 28px; }
  .wordmark { font: 600 17px/1 var(--serif); color: var(--muted); margin: 0 0 22px; letter-spacing: -.01em; }
  h1 { font: 600 26px/1.2 var(--serif); margin: 0 0 22px; letter-spacing: -.01em; }
  form { display: grid; gap: 14px; }
  label { display: grid; gap: 5px; color: var(--muted); font-size: 13px; font-weight: 500; }
  label.row { display: flex; align-items: center; gap: 9px; color: var(--ink); font-size: 15px; font-weight: 400; }
  input:not([type=checkbox]):not([type=radio]) { font: 15px var(--sans); padding: 10px 12px; border: 0; border-radius: 8px; background: var(--field); color: var(--ink);
    box-shadow: inset 0 0 0 1px var(--line); }
  input:focus { outline: none; box-shadow: inset 0 0 0 1.5px var(--blue) !important; }
  button { font: 500 14px/1 var(--sans); padding: 11px 16px; border: 0; border-radius: 8px; background: var(--ink); color: var(--paper); cursor: pointer; margin-top: 4px; }
  button.ghost { background: transparent; color: var(--ink); box-shadow: inset 0 0 0 1px var(--line); }
  :focus-visible { outline: 2px solid var(--blue); outline-offset: 2px; }
  a { color: var(--ink); text-underline-offset: 3px; }
  .error { color: var(--red); margin: 0 0 16px; }
  p { margin: 0 0 12px; } .muted { color: var(--muted); } .small { font-size: 13px; } .lead { font: 18px/1.45 var(--serif); }
  .after { margin-top: 18px; }
  .perms { list-style: none; margin: 0 0 22px; padding: 0; }
  .perms li { padding: 9px 0 9px 16px; position: relative; border-top: 1px solid var(--line); }
  .perms li::before { content: ""; position: absolute; left: 0; top: 13px; bottom: 13px; width: 3px; border-radius: 2px; background: var(--green); }
  form.buttons { grid-template-columns: 1fr 1fr; margin-bottom: 16px; }
</style></head>
<body><main><p class="wordmark">InMargin</p><h1>${title}</h1>${error ? `<p class="error">${error.replace(/</g, "&lt;")}</p>` : ""}${body}</main></body></html>`;
