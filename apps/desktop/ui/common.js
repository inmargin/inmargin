// Shared by the pages: Tauri's bridge, the texts in the person's language, and a word-level diff.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
// Windows has no shadow or rounded corners behind our windows: pages there paint their own (html.win in the styles).
const WIN = /Windows/.test(navigator.userAgent);
if (WIN) document.documentElement.classList.add("win");
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

/** The interface's language, as the app says it (the settings', else the system's). */
let LOCALE = "en";
const fill = (s, v) => (v ? s.replace(/\{(\w+)\}/g, (m, k) => (k in v ? String(v[k]) : m)) : s);
const t = (key, vars) => fill(STRINGS[LOCALE][key] ?? key, vars);
/** A text that depends on a count. Zero is plural in the three languages. */
const tn = (key, count, vars) => fill(STRINGS[LOCALE][`${key}_${count !== 0 && new Intl.PluralRules(TAGS[LOCALE]).select(count) === "one" ? "one" : "other"}`], { count, ...vars });
/** An icon of the design system, and a page's own (data-i says which). */
const icon = (name) => `<svg class="icon" viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>`;
for (const e of document.querySelectorAll("[data-i]")) e.innerHTML = icon(e.dataset.i);
/** An app's own icon, or its first letter. */
const appIcon = (a) => (a.icon ? `<img src="${a.icon}" alt="">` : `<i aria-hidden="true">${esc(a.name[0]?.toUpperCase())}</i>`);
/** A shortcut, each key on its own. */
const kbds = (k) => (WIN ? keys(k).split("+") : [...k]).map((x) => `<kbd class="kbd">${x}</kbd>`).join("");
const MODES = ["fix", "hint", "auto"];
/** Fills a page: data-t is an element's text, data-label its name for who can't see it, data-ph a placeholder. */
function localize() {
  document.documentElement.lang = TAGS[LOCALE];
  for (const e of document.querySelectorAll("[data-t]")) e.textContent = t(e.dataset.t);
  for (const e of document.querySelectorAll("[data-label]")) e.setAttribute("aria-label", t(e.dataset.label));
  for (const e of document.querySelectorAll("[data-ph]")) e.placeholder = t(e.dataset.ph);
}
const speak = (s) => { if (s.locale !== LOCALE || !document.documentElement.lang) { LOCALE = s.locale; localize(); return true; } return false; };
/** The app's state, with the page already in its language. */
const state = () => invoke("get_state").then((s) => { speak(s); return s; });

/** A shortcut as this system writes it: ⌃⌥↩ on a Mac, Ctrl+Alt+Enter on Windows. */
const keys = (k) => (WIN ? k.replace("⌃⌥", "Ctrl+Alt+").replace("↩", "↵").replace("⌫", "Backspace") : k);
/** Acts when the button is pressed, not on click: the pages redraw as the app's state changes, and a redraw between
 * press and release would swallow the click. */
const press = (el, fn) => { if (el) el.onpointerdown = (e) => { if (e.button === 0) { e.preventDefault(); fn(e); } }; };
// A page's errors go to the app (GET /state on a dev build shows them): the pages have no console to read.
const report = (msg) => invoke("page_error", { page: location.pathname, msg: String(msg).slice(0, 500) }).catch(() => {});
window.addEventListener("error", (e) => report(`${e.message} @${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => report(e.reason?.stack ?? e.reason));

/** "depend of" → "depend on": when one word changes, inline (depend ~~of~~ on); when more do, the whole phrase struck,
 * then the fix ("~~I'm agree~~ → I agree"), which reads better than a patchwork. The same as packages/ui's diff.ts. */
function diff(a, b) {
  const x = a.split(/(\s+)/), y = b.split(/(\s+)/);
  let p = 0; while (p < x.length && p < y.length && x[p] === y[p]) p++;
  let s = 0; while (s < x.length - p && s < y.length - p && x[x.length - 1 - s] === y[y.length - 1 - s]) s++;
  const gone = x.slice(p, x.length - s).join(""), came = y.slice(p, y.length - s).join("");
  const words = (t) => t.trim().split(/\s+/).filter(Boolean).length;
  if (words(gone) > 1 || words(came) > 1 || (gone.trim() && came.trim() && p === 0)) {
    return `<del>${esc(a)}</del> → <ins>${esc(b)}</ins>`;
  }
  const keep = (w) => esc(w.join(""));
  return `${keep(x.slice(0, p))}${gone.trim() ? `<del>${esc(gone)}</del>` : ""}${gone.trim() && came.trim() ? " " : ""}${came.trim() ? `<ins>${esc(came)}</ins>` : ""}${keep(x.slice(x.length - s))}`;
}
