// Shared by the pages: Tauri's bridge, words for categories, and a word-level diff for "depend of → depend on".
const { invoke } = window.__TAURI__.core;
// Windows has no popover material behind our windows (the Mac draws the card on the system's blur): pages there paint
// their own surface (html.win in the styles).
const WIN = /Windows/.test(navigator.userAgent);
if (WIN) document.documentElement.classList.add("win");
/** A shortcut as this system writes it: ⌃⌥↩ on a Mac, Ctrl+Alt+Enter on Windows. */
const keys = (k) => (WIN ? k.replace("⌃⌥", "Ctrl+Alt+").replace("↩", "↵").replace("⌫", "Backspace") : k);
/** Acts when the button is pressed, not on click: the pages redraw as the app's state changes, and a redraw between
 * press and release would swallow the click. */
const press = (el, fn) => { if (el) el.onpointerdown = (e) => { if (e.button === 0) { e.preventDefault(); fn(e); } }; };
const { listen } = window.__TAURI__.event;
// A page's errors go to the app (GET /state on a dev build shows them): the pages have no console to read.
const report = (msg) => invoke("page_error", { page: location.pathname, msg: String(msg).slice(0, 500) }).catch(() => {});
window.addEventListener("error", (e) => report(`${e.message} @${e.lineno}`));
window.addEventListener("unhandledrejection", (e) => report(e.reason?.stack ?? e.reason));
const CATEGORY = {
  grammar: "Grammar", preposition: "Preposition", article: "Article", verb_tense: "Verb tense", word_choice: "Word choice",
  collocation: "Collocation", word_order: "Word order", false_friend: "False friend", spelling: "Spelling",
  punctuation: "Punctuation", tone: "Tone", clarity: "Clarity", other: "Suggestion",
};
/** Four kinds, four pencils (as a reader sees them, not how the model labels them). */
const GROUP = {
  grammar: "correctness", preposition: "correctness", article: "correctness", verb_tense: "correctness", word_order: "correctness",
  spelling: "correctness", punctuation: "correctness",
  word_choice: "words", collocation: "words", false_friend: "words",
  clarity: "clarity", other: "clarity", tone: "tone",
};
const GROUP_NAME = { correctness: "Correctness", words: "Word choice", clarity: "Clarity", tone: "Tone", soft: "Could read better" };
/** What colors an issue: its kind, or amber for a suggestion (nothing wrong, could read better) of any kind. */
const group = (category, severity) => (severity === "suggestion" ? "soft" : GROUP[category] ?? "clarity");
const esc = (s) => String(s ?? "").replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
/** "depend of" → "depend on": when one word changes, inline (depend ~~of~~ on); when more do, the whole phrase struck,
 * then the fix ("~~I'm agree~~ → I agree"), which reads better than a patchwork. */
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
