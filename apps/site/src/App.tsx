// The landing page (inmargin.dev). The page is a sheet of notebook paper: a red margin rule runs down it, each
// section's name sits in the margin like a note, and the one moving thing is the hero's demo, the product at work.
import "@fontsource-variable/instrument-sans";
import "@fontsource-variable/newsreader";
import "@fontsource-variable/newsreader/wght-italic.css";
import "@fontsource/jetbrains-mono/400.css";
import { useEffect, useState } from "react";
import { Demo } from "./Demo";
import "./styles.css";

const GITHUB = "https://github.com/inmargin/inmargin";
/** The signed, notarized build: the latest GitHub release's .dmg (also published under this fixed name). */
const DOWNLOAD = `${GITHUB}/releases/latest/download/InMargin.dmg`;
/** The Windows installer, published next to it. */
const DOWNLOAD_WIN = `${GITHUB}/releases/latest/download/InMargin-setup.exe`;

/** Windows visitors get the Windows installer first (the server renders the Mac's; the client switches). */
function useWindows() {
  const [win, set] = useState(false);
  useEffect(() => set(/Windows/.test(navigator.userAgent)), []);
  return win;
}

function Downloads({ win }: { win: boolean }) {
  return win
    ? <><a className="btn primary" href={DOWNLOAD_WIN}>Download for Windows</a><a className="btn" href={DOWNLOAD}>Mac</a></>
    : <><a className="btn primary" href={DOWNLOAD}>Download for Mac</a><a className="btn" href={DOWNLOAD_WIN}>Windows</a></>;
}
/** The web app: history, mistakes, connecting agents. */
const APP = __WEB_URL__;

/** Who is signed in, asked of the identity provider once the page is up (the server renders the signed-out page). */
function useSession() {
  const [s, set] = useState<{ email?: string } | null>(null);
  useEffect(() => {
    fetch(`${__AUTH_URL__}/session`, { credentials: "include" })
      .then((r) => r.json())
      .then((j) => j.signed_in && set({ email: j.email }))
      .catch(() => {});
  }, []);
  return s;
}

function Section({ note, id, children }: { note: string; id?: string; children: React.ReactNode }) {
  return (
    <section className="sheet" id={id}>
      <p className="margin-note">{note}</p>
      <div className="body">{children}</div>
    </section>
  );
}

const PATTERNS = [
  { n: 7, from: "depend", gone: "of", came: "on", pencil: "correctness", eg: "It will depend of the review." },
  { n: 4, from: "", gone: "I’m agree", came: "I agree", pencil: "correctness", eg: "I’m agree, let’s keep it simple." },
  { n: 3, from: "discuss", gone: "about", came: "", pencil: "words", eg: "We need to discuss about the roadmap." },
  { n: 2, from: "", gone: "Fazem", came: "Faz", pencil: "correctness", eg: "Fazem dois anos que trabalho aqui." },
];

export function App() {
  const session = useSession();
  const win = useWindows();
  return (
    <div className="paper">
      <a className="skip" href="#main">Skip to content</a>
      <header className="top">
        <a className="wordmark" href="/">InMargin</a>
        <nav aria-label="Main">
          <a href="#memory">Memory</a>
          <a href="#agents">Agents</a>
          <a href="#yours">Self-host</a>
          <a href={GITHUB}>GitHub</a>
        </nav>
        {session
          ? <a className="btn small" href={APP} title={session.email ? `Signed in as ${session.email}` : undefined}>Open the app</a>
          : <a className="btn small" href={APP}>Sign in</a>}
      </header>

      <main id="main">
        <section className="hero">
          <div className="hero-copy">
            <h1>A second reader in the margin of everything you write.</h1>
            <p className="lede">
              InMargin reads along as you type in Slack, Mail or any app on your Mac or PC. It underlines what could be better
              and tells you why, with a hint before the answer, in any language, with the model you choose.
            </p>
            <div className="ctas">
              <Downloads win={win} />
            </div>
            <p className="fine">Free and open source. macOS (Apple silicon) and Windows 10 and 11. Or <a href={`${GITHUB}#readme`}>run your own server</a>.</p>
          </div>
          <Demo />
        </section>

        <Section note="Hint first">
          <h2>You learn it when you find it yourself.</h2>
          <p>
            Most checkers fix the sentence and you make the same slip tomorrow. InMargin points at it and gives you a
            nudge. If you want the answer, it is one click away, with a line on why. Errors are red; what is correct but
            could read better is amber; word choice blue, clarity green, tone purple.
          </p>
          <ol className="steps">
            <li><span className="step-k">Hint</span><span className="step-v">Check the little word that follows this verb.</span></li>
            <li><span className="step-k">Answer</span><span className="step-v">depend <del>of</del> <ins>on</ins></span></li>
            <li><span className="step-k">Why</span><span className="step-v">Depend takes on: it depends on the review.</span></li>
          </ol>
        </Section>

        <Section note="Anywhere">
          <h2>Any app, any language, any model.</h2>
          <dl className="facts">
            <div><dt>Where you already type</dt><dd>It reads the focused text field through the system's accessibility (macOS Accessibility, Windows UI Automation), so it works in Slack, Mail, Chrome, Notes and native apps. No plugin per app.</dd></div>
            <div><dt>Whatever language you write</dt><dd>The language is detected on your computer. In your own language it catches slips; in another one, also what a learner gets wrong, with hints in yours.</dd></div>
            <div><dt>The model you trust</dt><dd>Any OpenAI-compatible API, hosted or local. What it is told lives in plain text files you can rewrite.</dd></div>
          </dl>
        </Section>

        <Section note="Memory" id="memory">
          <h2>What you send becomes a memory of how you write.</h2>
          <p>
            When you send a message, it is kept with its mistakes and what you did about each one. The same mistake
            across messages becomes a pattern, per language. You choose what is kept: everything, only sentences with a
            mistake, or nothing.
          </p>
          <ol className="patterns" aria-label="Example: the mistakes that keep coming back">
            {PATTERNS.map((p) => (
              <li key={p.gone} className={p.pencil}>
                <span className="count">{p.n}×</span>
                <span className="what">{p.from && `${p.from} `}<del>{p.gone}</del>{p.came && <> <ins>{p.came}</ins></>}</span>
                <span className="eg">{p.eg}</span>
              </li>
            ))}
          </ol>
        </Section>

        <Section note="Agents" id="agents">
          <h2>Your agents read it too.</h2>
          <p>
            An MCP server gives any assistant your checker and your memory. It can proofread before you send, coach you
            on the mistakes you repeat, or draft in your voice without them. It signs in as you and asks what it may read.
          </p>
          <pre className="code"><code><span className="c">$</span> claude mcp add --transport http inmargin https://your-server/mcp{"\n\n"}<span className="c">&gt;</span> What do I keep getting wrong in English?{"\n"}<span className="out">writing_profile → 412 messages, 3.1 mistakes per 100 words.{"\n"}Most frequent: depend of → on (7×), I’m agree → I agree (4×)…</span></code></pre>
          <p className="small">Or build on it yourself: one OpenAPI contract, a typed TypeScript SDK, every list filterable by language.</p>
        </Section>

        <Section note="Yours" id="yours">
          <h2>Run it on your own server, change how it thinks.</h2>
          <dl className="facts">
            <div><dt>Self-hosted</dt><dd>Bun, Postgres and Redis. Your writing stays on your server and goes only to the model you point it at.</dd></div>
            <div><dt>Prompts in files</dt><dd>How strict it is, what it flags, the voice of its hints: point <code>PROMPTS_DIR</code> at your own versions. No fork.</dd></div>
            <div><dt>Private by default</dt><dd>Password fields are never read. Exclude apps, pause it from the menu bar, and send text only to a provider that keeps nothing.</dd></div>
          </dl>
        </Section>

        <section className="close">
          <h2>Write the way you mean it.</h2>
          <div className="ctas">
            <Downloads win={win} />
            <a className="btn" href={APP}>{session ? "Open the app" : "Sign in"}</a>
          </div>
          <p className="fine">Install it, sign in, and write anywhere. What you send shows up in the <a href={APP}>web app</a>.</p>
        </section>
      </main>

      <footer className="foot">
        <span className="wordmark">InMargin</span>
        <span>Open source: the server under AGPL-3.0, the Mac app and packages under MIT.</span>
        <a href="/llms.txt">llms.txt</a>
      </footer>
    </div>
  );
}
