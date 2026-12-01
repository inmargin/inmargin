// How an agent or another app reaches the same memory: the MCP server (for Claude, ChatGPT, editors) and the API.
import { useState } from "react";

const MCP = `${__MCP_URL__}/mcp`;
const TOOLS: [string, string][] = [
  ["check_text", "Proofread a text: each issue with its fix and why, and a smoother version."],
  ["rewrite_text", "Rewrite a text in a tone: formal, casual, concise, friendly."],
  ["writing_profile", "How you write: totals per language and your most frequent mistakes."],
  ["list_patterns", "Mistakes that repeat, most frequent first."],
  ["list_mistakes", "Every time a mistake was made, with the sentence."],
  ["search_writing", "What you wrote, with the mistakes marked in place."],
  ["get_sample", "One text you sent, with its notes."],
];

export function Agents() {
  return (
    <article className="agents">
      <h1>Agents</h1>
      <p className="trend">Give an assistant your writing memory: it can proofread before you send, coach you on the mistakes you repeat, or write in your voice without them. It signs in as you and asks what it may read.</p>
      <section>
        <h2>Claude Code</h2>
        <Copy text={`claude mcp add --transport http inmargin ${MCP}`} />
      </section>
      <section>
        <h2>Any MCP client</h2>
        <p className="muted small">Add a remote (streamable HTTP) server with this address. It signs in through OAuth on its own.</p>
        <Copy text={MCP} />
      </section>
      <section>
        <h2>Tools</h2>
        <dl className="tools">
          {TOOLS.map(([n, d]) => <div key={n}><dt><code>{n}</code></dt><dd>{d}</dd></div>)}
        </dl>
      </section>
      <section>
        <h2>Your own app</h2>
        <p className="muted small">The same memory through the API and its TypeScript SDK: samples, issues, patterns and stats, per language.</p>
        <Copy text={`import { createClient } from "@inmargin/sdk";\nconst inmargin = createClient({ baseUrl: "${__API_AUDIENCE__}", token });\nconst { items } = await inmargin.patterns.list({ language: "en", min_count: 2 });`} />
      </section>
    </article>
  );
}

function Copy({ text }: { text: string }) {
  const [done, setDone] = useState(false);
  return (
    <div className="copy">
      <pre><code>{text}</code></pre>
      <button onClick={() => navigator.clipboard.writeText(text).then(() => { setDone(true); setTimeout(() => setDone(false), 1500); })}>{done ? "Copied" : "Copy"}</button>
    </div>
  );
}
