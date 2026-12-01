// The hero: a message being written in a chat app, InMargin reading along. It types, checks, underlines; a note opens
// in the margin with a hint first; then the answer; then the fix goes in, and the next one. The server renders one
// moment of it (the first hint open), which is also what a reader who prefers less motion sees.
import { useEffect, useState } from "react";

type Issue = { original: string; fix: string; kind: string; pencil: "correctness" | "words"; hint: string; why: string };
const ISSUES: Issue[] = [
  { original: "depend of", fix: "depend on", kind: "Preposition", pencil: "correctness", hint: "Check the little word that follows this verb.", why: "Depend takes on: it depends on the review." },
  { original: "I'm agree", fix: "I agree", kind: "Grammar", pencil: "correctness", hint: "Is agree a state here, or something you do?", why: "Agree is a verb: it needs no am before it." },
  { original: "until Friday", fix: "by Friday", kind: "Preposition", pencil: "correctness", hint: "Is Friday where a stretch of time ends, or a deadline?", why: "By marks a deadline; until, how long something lasts." },
  { original: "fast call", fix: "quick call", kind: "Word choice", pencil: "words", hint: "Which word usually goes with call?", why: "People say a quick call; fast is about speed." },
];
// The message, as pieces of text and issues (by index).
const PARTS: (string | number)[] = ["The release will ", 0, " the review, so ", 1, " we ship it ", 2, ". Let’s do a ", 3, " after lunch?"];
const FULL = PARTS.map((p) => (typeof p === "number" ? ISSUES[p]!.original : p)).join("");

// The script, in seconds.
const TYPED = 3.4, CHECKED = 4.1, LOOP = 17.5;
const STEPS = [ // per issue walked through: when its note opens, when the answer shows, when the fix goes in
  { issue: 0, open: 4.8, answer: 6.9, apply: 8.9 },
  { issue: 1, open: 9.6, answer: 11.7, apply: 13.7 },
];
const STILL = 5.6; // the moment drawn on the server: the first hint open

function useTime() {
  const [t, setT] = useState(STILL);
  useEffect(() => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    let raf = 0, start = performance.now(), visible = true;
    const el = document.getElementById("demo");
    const io = el && new IntersectionObserver(([e]) => { visible = !!e?.isIntersecting; });
    if (el && io) io.observe(el);
    const tick = (now: number) => {
      if (visible) setT(((now - start) / 1000) % LOOP);
      else start = now - t * 1000;
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => { cancelAnimationFrame(raf); io?.disconnect(); };
  }, []);
  return t;
}

export function Demo() {
  const t = useTime();
  const applied = new Set(STEPS.filter((s) => t >= s.apply).map((s) => s.issue));
  const step = STEPS.find((s) => t >= s.open && t < s.apply);
  const chars = t < TYPED ? Math.floor((t / TYPED) * FULL.length) : Infinity;
  const checking = t >= TYPED && t < CHECKED;
  const marked = t >= CHECKED;
  const open = ISSUES.length - applied.size;
  const fading = t > LOOP - 0.6;

  // The text so far, with the issues underlined once checked.
  let left = chars;
  const text = PARTS.map((p, i) => {
    if (left <= 0) return null;
    const isIssue = typeof p === "number";
    const words = isIssue ? (applied.has(p) ? ISSUES[p]!.fix : ISSUES[p]!.original) : p;
    const shown = words.slice(0, left);
    left -= words.length;
    if (!isIssue || !marked || applied.has(p)) return <span key={i} className={isIssue && applied.has(p) ? "fixed" : undefined}>{shown}</span>;
    return <mark key={i} className={`${ISSUES[p]!.pencil}${step?.issue === p ? " on" : ""}`}>{shown}</mark>;
  });

  const note = step && ISSUES[step.issue]!;
  const answered = step && t >= step.answer;
  return (
    <figure className={`demo${fading ? " fading" : ""}`} id="demo" aria-label="InMargin reading along as a message is written in a chat app: it underlines four slips, then gives a hint for the first before its answer.">
      <div className="chat">
        <div className="chat-head"><span className="chan"># release</span><span className="muted">3 members</span></div>
        <div className="history">
          <p><b>Ana</b> Can we ship the new onboarding this week?</p>
        </div>
        <div className="composer">
          <p className="typed">{text}{t < TYPED && <span className="caret" />}</p>
          <span className={`badge${checking ? " checking" : ""}${marked && open ? "" : marked ? " ok" : ""}`} aria-hidden="true">
            {checking ? "" : marked ? (open || "✓") : ""}
          </span>
        </div>
      </div>
      <div className="note-slot" aria-live="off">
        {note && (
          <aside className={`note ${note.pencil}`} key={step!.issue}>
            <span className="kind">{note.kind}</span>
            {answered
              ? <p className="answer"><del>{note.original}</del> <ins>{note.fix}</ins></p>
              : <p className="hint">{note.hint}</p>}
            {answered && <p className="why">{note.why}</p>}
            <div className="actions">
              {answered ? <span className={`btn go${t >= step!.apply - 0.5 ? " pressed" : ""}`}>Apply fix</span>
                : <span className={`btn${t >= step!.answer - 0.5 ? " pressed" : ""}`}>Show answer</span>}
              <span className="btn quiet">Ignore</span>
            </div>
          </aside>
        )}
      </div>
    </figure>
  );
}
