// End-to-end check of the agent surface: the MCP server (its OAuth challenge, a client registering itself, then the
// tools over the user's memory), that a token for the API alone is refused there, and the CLI (its sign-in, its session,
// its commands).
//   bun scripts/agents.ts           (auth, api, worker and mcp running; LLM_PROVIDER=fake gives fixed answers)
import { createClient } from "@inmargin/sdk";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const AUTH = process.env.AUTH_URL ?? "http://localhost:41710";
const API = process.env.API_URL ?? "http://localhost:41711";
const MCP = process.env.MCP_URL ?? "http://localhost:41714";
const REDIRECT = "http://127.0.0.1:41799/callback";

const step = (name: string, ok: boolean, detail?: unknown) => { console.log(`${ok ? "✓" : "✗"} ${name}`, ok ? "" : detail ?? ""); if (!ok) process.exit(1); };
const form = (o: Record<string, string>) => ({ method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: new URLSearchParams(o) });
const b64url = (b: ArrayBuffer | Uint8Array) => Buffer.from(b as ArrayBuffer).toString("base64url");

/** A browser: a cookie jar, following the identity provider's pages by hand (signing up, consenting). */
function browser(email: string) {
  const jar = new Map<string, string>();
  const go = async (url: string, init: RequestInit = {}) => {
    const res = await fetch(new URL(url, AUTH), { ...init, redirect: "manual", headers: { ...init.headers, cookie: [...jar].map(([k, v]) => `${k}=${v}`).join("; ") } });
    for (const c of res.headers.getSetCookie()) { const [kv] = c.split(";"); const i = kv!.indexOf("="); jar.set(kv!.slice(0, i), kv!.slice(i + 1)); }
    return res;
  };
  return async (url: string) => {
    let loc = url;
    for (let i = 0; i < 10; i++) {
      const page = new URL(loc, AUTH);
      if (!page.href.startsWith(AUTH)) return page;
      const res = page.pathname === "/sign-in" ? await go(page.href.replace("/sign-in", "/sign-up"), form({ email, password: "agents-password-1", name: "Ana" }))
        : page.pathname === "/consent" ? await go(page.href, form({ accept: "yes" }))
        : await go(page.href);
      loc = res.headers.get("location") ?? "";
      if (!loc) throw new Error(`stuck at ${page.pathname}: ${res.status}`);
    }
    throw new Error("too many redirects");
  };
}

/** A token for `resource` with `scope`, through a client that registers itself (what an MCP client does). */
async function token(authorize: ReturnType<typeof browser>, scope: string, resource: string) {
  const reg = await (await fetch(`${AUTH}/api/auth/oauth2/register`, { method: "POST", headers: { "content-type": "application/json" },
    body: JSON.stringify({ client_name: "agents test", redirect_uris: [REDIRECT], application_type: "native", token_endpoint_auth_method: "none", grant_types: ["authorization_code"] }) })).json() as { client_id: string };
  const verifier = b64url(crypto.getRandomValues(new Uint8Array(32)));
  const challenge = b64url(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  const back = await authorize(`${AUTH}/api/auth/oauth2/authorize?${new URLSearchParams({ response_type: "code", client_id: reg.client_id, redirect_uri: REDIRECT,
    state: "s", scope, code_challenge: challenge, code_challenge_method: "S256", resource })}`);
  const t = await (await fetch(`${AUTH}/api/auth/oauth2/token`, form({ grant_type: "authorization_code", code: back.searchParams.get("code") ?? "", redirect_uri: REDIRECT,
    client_id: reg.client_id, code_verifier: verifier, resource }))).json() as { access_token: string };
  return t.access_token;
}

// 1. the challenge: no token → 401 pointing at the metadata, which names the identity provider
let m = await fetch(`${MCP}/mcp`, { method: "POST", headers: { "content-type": "application/json" }, body: "{}" });
const challenge = m.headers.get("www-authenticate") ?? "";
step("mcp: no token → 401 pointing at its metadata", m.status === 401 && challenge.includes("resource_metadata="), challenge);
const meta = await (await fetch(challenge.match(/resource_metadata="([^"]+)"/)![1]!)).json() as { resource: string; authorization_servers: string[] };
step("mcp: protected resource metadata names the identity provider", meta.authorization_servers[0]?.startsWith(AUTH) ?? false, meta);

// 2. a user with some memory: two samples with the same mistake, one in Portuguese
const ana = browser(`agents+${Date.now()}@inmargin.dev`);
const api = createClient({ baseUrl: API, token: await token(ana, "openid check memory:read memory:write", API) });
const now = Date.now();
const issue = (text: string, original: string, fix: string, action: "none" | "revealed" = "none") => {
  const start = text.indexOf(original);
  return { start, end: start + original.length, original, fix, category: "preposition" as const, severity: "error" as const, hint: "Check the preposition after this verb.", explanation: "We say depend on.", action };
};
const t1 = "The release will depend of the review tomorrow.";
const t2 = "Everything should depend of how fast we move.";
const s1 = await api.samples.create({ id: crypto.randomUUID(), text: t1, app: "com.tinyspeck.slackmacgap", language: "en", source: "typing", captured_at: new Date(now - 60_000).toISOString(), issues: [issue(t1, "depend of", "depend on", "revealed")] });
await api.samples.create({ id: crypto.randomUUID(), text: t2, app: "com.apple.mail", language: "en", source: "typing", captured_at: new Date(now).toISOString(), issues: [issue(t2, "depend of", "depend on")] });
await api.samples.create({ id: crypto.randomUUID(), text: "Fazem dois anos que trabalho aqui.", language: "pt", source: "typing", captured_at: new Date(now).toISOString(),
  issues: [{ start: 0, end: 5, original: "Fazem", fix: "Faz", category: "grammar", severity: "error", hint: "Esse verbo, indicando tempo, concorda com quê?", explanation: "Fazer indicando tempo é impessoal.", action: "none" }] });

// 3. a token for the MCP server, and the tools
const mcpToken = await token(ana, "openid check memory:read", meta.resource);
const rpc = async (method: string, params: unknown, t = mcpToken) => {
  const res = await fetch(`${MCP}/mcp`, { method: "POST", headers: { authorization: `Bearer ${t}`, "content-type": "application/json", accept: "application/json, text/event-stream" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method, params }) });
  return { status: res.status, body: res.status === 200 ? await res.json() as any : await res.text() };
};
let x = await rpc("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "agents test", version: "0" } });
step("mcp: initialize, with instructions", x.status === 200 && !!x.body?.result?.instructions?.includes("writing_profile"), x);
x = await rpc("tools/list", {});
const names = (x.body?.result?.tools ?? []).map((t: { name: string }) => t.name);
step("mcp: the tools", ["check_text", "rewrite_text", "writing_profile", "list_patterns", "list_mistakes", "search_writing", "get_sample"].every((n) => names.includes(n)), names);
const tool = async (name: string, args: unknown) => (await rpc("tools/call", { name, arguments: args })).body?.result?.content?.[0]?.text ?? "";

let out = await tool("writing_profile", {});
step("mcp: writing_profile (totals, languages, top mistake with its key)", out.includes("3 samples") && out.includes("pt 1 samples") && out.includes('2× "depend of" → "depend on"') && out.includes("key=depend of→depend on"), out);
out = await tool("writing_profile", { language: "pt" });
step("mcp: writing_profile in one language", out.includes("1 samples") && out.includes("Fazem") && !out.includes("depend of"), out);
out = await tool("list_patterns", {});
step("mcp: list_patterns (repeated only by default)", out.includes("depend of") && !out.includes("Fazem"), out);
out = await tool("list_mistakes", { pattern: "depend of→depend on" });
step("mcp: list_mistakes of a pattern, with what was done", out.split("\n- ").length === 2 && out.includes("answer shown") && out.includes(`sample_id=${s1.id}`), out);
out = await tool("search_writing", { query: "release" });
step("mcp: search_writing marks issues in place", out.includes("The release will [depend of → depend on] the review") && !out.includes("Everything"), out);
out = await tool("get_sample", { sample_id: s1.id });
step("mcp: get_sample", out.includes(`sample_id=${s1.id}`) && out.includes("com.tinyspeck.slackmacgap"), out);
out = await tool("check_text", { text: "It will depend of the review." });
step("mcp: check_text gives fixes", out.includes("depend on") && out.includes("marked:"), out);
out = await tool("rewrite_text", { text: "It will depend of the review.", tone: "formal" });
step("mcp: rewrite_text", out.length > 10, out);

// 4. what is refused
x = await rpc("tools/list", {}, await token(ana, "openid memory:read", API));
step("mcp: a token for the API alone is refused", x.status === 401, x.status);
const readOnly = await token(ana, "openid memory:read", meta.resource);
x = await rpc("tools/list", {}, readOnly);
const ro = (x.body?.result?.tools ?? []).map((t: { name: string }) => t.name);
step("mcp: without the check scope, no check tools", ro.includes("writing_profile") && !ro.includes("check_text"), ro);

// 5. the CLI, as people install it (built, run by Node): the browser goes through consent and ends on its port
const CLI = join(import.meta.dir, "../packages/cli");
await Bun.$`bun run build`.cwd(CLI).quiet();
const home = mkdtempSync(join(tmpdir(), "inmargin-cli-"));
const spawn = (args: string[], stdin?: string) => Bun.spawn(["node", join(CLI, "dist/inmargin.js"), ...args], {
  env: { ...process.env, XDG_CONFIG_HOME: home, INMARGIN_URL: API, INMARGIN_TOKEN: "" }, stdout: "pipe", stderr: "pipe", stdin: stdin === undefined ? "ignore" : new Blob([stdin]) });
const cli = async (args: string[], stdin?: string) => {
  const p = spawn(args, stdin);
  const [out, err, code] = await Promise.all([new Response(p.stdout).text(), new Response(p.stderr).text(), p.exited]);
  return { out, err, code };
};
let c = await cli(["stats"]);
step("cli: not signed in is exit 3, with what to run", c.code === 3 && c.err.includes("inmargin login"), c);
const login = spawn(["login"]);
let printed = "";
const errs = login.stderr.pipeThrough(new TextDecoderStream()).getReader();
while (!/authorize\S+\s/.test(printed)) { const { value, done } = await errs.read(); if (done) break; printed += value; }
const landed = await ana(printed.match(/https?:\/\/\S+\/oauth2\/authorize\S+/)?.[0] ?? "");
step("cli login: the browser is sent back to this computer", landed.hostname === "127.0.0.1" && !!landed.searchParams.get("code"), landed.href);
const forged = new URL(landed); forged.searchParams.set("state", "another");
step("cli login: an answer that isn't to this sign-in is ignored", (await fetch(forged)).status === 404);
await fetch(landed);
step("cli login finishes", (await login.exited) === 0);
c = await cli(["whoami", "--json"]);
step("cli whoami: only what it needs (it can't write to the memory)", c.code === 0 && JSON.parse(c.out).scopes.includes("memory:read") && !JSON.parse(c.out).scopes.includes("memory:write"), c);
c = await cli(["check"], "It will depend of the review.\n");
step("cli check: a text from stdin, marked, with its fix", c.code === 0 && c.out.includes("[depend of → depend on]"), c);
c = await cli(["rewrite", "It will depend of the review.", "--tone", "formal"]);
step("cli rewrite", c.code === 0 && c.out.trim().length > 10, c);
c = await cli(["stats", "--from", "7d"]);
step("cli stats", c.code === 0 && c.out.includes("3 texts") && c.out.includes("pt: 1 text,"), c);
c = await cli(["patterns"]);
step("cli patterns: the repeated ones, with their key", c.code === 0 && c.out.includes("2×") && c.out.includes("key: depend of→depend on") && !c.out.includes("Fazem"), c);
c = await cli(["mistakes", "depend of→depend on"]);
step("cli mistakes of a pattern", c.code === 0 && c.out.match(/ in: /g)?.length === 2 && c.out.includes("answer shown"), c);
c = await cli(["search", "release"]);
step("cli search", c.code === 0 && c.out.includes("The release will [depend of → depend on] the review") && !c.out.includes("Everything"), c);
c = await cli(["search", "--category"]);
step("cli: wrong usage is exit 2", c.code === 2 && (await cli(["nope"])).code === 2 && (await cli(["stats", "--from", "soon"])).code === 2, c);
// an access token past its time: several commands at once refresh it once, and all of them go on
const file = join(home, "inmargin/credentials.json");
const stored = JSON.parse(readFileSync(file, "utf8"));
stored.servers[API].tokens.expires_at = 0;
writeFileSync(file, JSON.stringify(stored));
const together = await Promise.all(Array.from({ length: 5 }, () => cli(["whoami"])));
step("cli: an expired session is refreshed once by commands run together", together.every((r) => r.code === 0), together);
step("cli: and it still works after", (await cli(["whoami"])).code === 0);
c = await cli(["logout"]);
step("cli logout", c.code === 0 && (await cli(["whoami"])).code === 3, c);

console.log("\nagents ok");
process.exit(0);
