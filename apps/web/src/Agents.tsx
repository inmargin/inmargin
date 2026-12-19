// How an agent reaches the same memory: the MCP server (for Claude, ChatGPT, editors), or the CLI in a terminal.
import type { Key } from "@inmargin/i18n";
import { useState } from "react";
import { useT } from "./i18n";

const MCP = `${__MCP_URL__}/mcp`;
const TOOLS: [string, Key][] = [["check_text", "p_t_check"], ["rewrite_text", "p_t_rewrite"], ["writing_profile", "p_t_profile"], ["list_patterns", "p_t_patterns"], ["list_mistakes", "p_t_mistakes"], ["search_writing", "p_t_search"], ["get_sample", "p_t_sample"]];

export function Agents() {
  const { t } = useT();
  return (
    <article className="agents">
      <h1>{t("p_agents")}</h1>
      <p className="t2">{t("p_agents_sub")}</p>
      <section><h2>Claude Code</h2><Copy text={`claude mcp add --transport http inmargin ${MCP}`} /></section>
      <section><h2>{t("p_agents_any")}</h2><p className="t2 sm">{t("p_agents_any_sub")}</p><Copy text={MCP} /></section>
      <section><h2>{t("p_agents_terminal")}</h2><p className="t2 sm">{t("p_agents_terminal_sub")}</p>
        <Copy text="npm i -g https://github.com/inmargin/inmargin/releases/download/cli/inmargin-cli.tgz" /><Copy text="inmargin login" /><Copy text="npx skills add inmargin/inmargin" /></section>
      <section><h2>{t("p_tools")}</h2><dl className="group tools">{TOOLS.map(([n, d]) => <div className="row" key={n}><dt><code>{n}</code></dt><dd>{t(d)}</dd></div>)}</dl></section>
    </article>
  );
}

function Copy({ text }: { text: string }) {
  const { t } = useT(), [done, setDone] = useState(false);
  return (
    <div className="copy">
      <pre><code>{text}</code></pre>
      <button className="btn" onClick={() => navigator.clipboard.writeText(text).then(() => { setDone(true); setTimeout(() => setDone(false), 1500); })}>{t(done ? "copied" : "copy")}</button>
    </div>
  );
}
