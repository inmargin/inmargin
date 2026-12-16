// Signing in and staying signed in. The CLI is a public OAuth client: it registers itself with the server's identity
// provider once (as an MCP client does), then runs authorization code + PKCE, returning to a port of this computer. When
// the browser is on another computer it can't reach that port: pasting the address it ended on does the same.
// Tokens live in ~/.config/inmargin/credentials.json (0600), per server.
import { spawn } from "node:child_process";
import { chmod, mkdir, readFile, rename, rm, stat, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { homedir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const HOSTED = "https://api.inmargin.dev";
const SCOPES = "openid profile offline_access check memory:read";
const DIR = join(process.env.XDG_CONFIG_HOME || join(homedir(), ".config"), "inmargin");
const FILE = join(DIR, "credentials.json");
const LOCK = join(DIR, "refresh.lock");

type Tokens = { access_token: string; refresh_token?: string; expires_at: number };
/** `scope`: what the client registered for; a CLI asking for something else registers again. */
type Server = { client_id: string; scope: string; token_url: string; tokens?: Tokens };
type Store = { current?: string; servers: Record<string, Server> };

export class AuthError extends Error {}

async function load(): Promise<Store> {
  try {
    return JSON.parse(await readFile(FILE, "utf8")) as Store;
  } catch {
    return { servers: {} };
  }
}

/** Written aside and moved into place: another command never reads half a file. */
async function save(s: Store) {
  await mkdir(DIR, { recursive: true, mode: 0o700 });
  const tmp = `${FILE}.${process.pid}`;
  await writeFile(tmp, JSON.stringify(s, null, 2), { mode: 0o600 });
  await chmod(tmp, 0o600);
  await rename(tmp, FILE);
}

const clean = (url: string) => {
  if (!URL.canParse(url)) throw new AuthError(`not a server address: ${url} (e.g. ${HOSTED})`);
  return url.replace(/\/+$/, "");
};
const loginTo = (api: string) => `run \`inmargin login${api === HOSTED ? "" : ` --server ${api}`}\``;

/** The API to talk to: --server, else INMARGIN_URL, else the last one signed in to, else the hosted one. */
export const server = async (flag?: string) => clean(flag ?? (process.env.INMARGIN_URL || ((await load()).current ?? HOSTED)));

/** The servers signed in to before, and the one commands use when nothing else picks one. */
export async function known() {
  const s = await load();
  return { current: await server(), servers: Object.entries(s.servers).map(([url, v]) => ({ url, signed_in: !!v.tokens })) };
}

/** Makes `url` the current server. */
export async function use(url: string) {
  const s = await load();
  const u = clean(url);
  if (!s.servers[u]?.tokens) throw new AuthError(`not signed in to ${u}: ${loginTo(u)}`);
  await save({ ...s, current: u });
  return u;
}

/** Where the API's identity provider is, from the API's own openapi.json. */
async function discover(api: string) {
  try {
    const doc = await (await fetch(`${api}/v1/openapi.json`)).json() as {
      components: { securitySchemes: { oauth2: { flows: { authorizationCode: { authorizationUrl: string; tokenUrl: string } } } } };
    };
    const { authorizationUrl, tokenUrl } = doc.components.securitySchemes.oauth2.flows.authorizationCode;
    const meta = await (await fetch(`${new URL(authorizationUrl).origin}/.well-known/oauth-authorization-server`)).json() as { registration_endpoint: string };
    return { authorizationUrl, tokenUrl, registration: meta.registration_endpoint };
  } catch {
    throw new AuthError(`no InMargin server answers at ${api}`);
  }
}

const b64url = (b: ArrayBuffer | Uint8Array) => Buffer.from(b as ArrayBuffer).toString("base64url");
const random = (n: number) => b64url(crypto.getRandomValues(new Uint8Array(n)));

async function tokenRequest(tokenUrl: string, body: Record<string, string>): Promise<Tokens> {
  const res = await fetch(tokenUrl, { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: new URLSearchParams(body) });
  const t = await res.json().catch(() => ({})) as { access_token?: string; refresh_token?: string; expires_in?: number; error_description?: string; error?: string };
  if (!res.ok || !t.access_token) throw new AuthError(`sign-in failed: ${t.error_description ?? t.error ?? res.status}`);
  return { access_token: t.access_token, refresh_token: t.refresh_token, expires_at: Date.now() + (t.expires_in ?? 3600) * 1000 };
}

async function register(endpoint: string): Promise<string> {
  const res = await fetch(endpoint, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({
    client_name: "InMargin CLI", redirect_uris: ["http://127.0.0.1/callback"], application_type: "native",
    token_endpoint_auth_method: "none", grant_types: ["authorization_code", "refresh_token"], scope: SCOPES,
  }) });
  const c = await res.json().catch(() => ({})) as { client_id?: string; error_description?: string };
  if (!res.ok || !c.client_id) throw new AuthError(`the server refused this CLI: ${c.error_description ?? res.status}`);
  return c.client_id;
}

/** Where the browser ends with this sign-in's `state`: on our port, or pasted in the terminal. */
async function comeback(state: string, begin: (redirect: string) => void, log: (s: string) => void): Promise<{ url: URL; redirect: string }> {
  const done = Promise.withResolvers<URL>();
  const http = createServer((req, res) => {
    const u = new URL(req.url ?? "/", "http://127.0.0.1");
    if (u.pathname !== "/callback" || u.searchParams.get("state") !== state) return void res.writeHead(404).end("not found");
    res.writeHead(200, { connection: "close" }).end(u.searchParams.has("code") ? "Signed in to InMargin. You can close this tab." : "Not signed in. You can close this tab.");
    done.resolve(u);
  });
  await new Promise<void>((r) => http.listen(0, "127.0.0.1", r));
  const redirect = `http://127.0.0.1:${(http.address() as AddressInfo).port}/callback`;
  const input = process.stdin.isTTY ? createInterface({ input: process.stdin }) : undefined;
  input?.on("line", (line) => {
    if (!line.trim()) return;
    const u = URL.parse(line.trim());
    if (u?.searchParams.get("state") === state) done.resolve(u);
    else log("That isn't the address this sign-in ends on. Copy all of it, from http://127.0.0.1 on.");
  });
  input?.on("SIGINT", () => process.exit(130));
  begin(redirect);
  try {
    return { url: await done.promise, redirect };
  } finally {
    input?.close();
    http.close();
  }
}

export async function login(api: string, log: (s: string) => void) {
  const { authorizationUrl, tokenUrl, registration } = await discover(api);
  const before = (await load()).servers[api];
  const client = before?.scope === SCOPES ? before.client_id : await register(registration);
  const [verifier, state] = [random(32), random(16)];
  const challenge = b64url(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  const { url: back, redirect } = await comeback(state, (redirect_uri) => {
    const url = `${authorizationUrl}?${new URLSearchParams({
      response_type: "code", client_id: client, redirect_uri, scope: SCOPES, state, resource: api, code_challenge: challenge, code_challenge_method: "S256",
    })}`;
    log(`Open this address to sign in:\n\n  ${url}\n`);
    if (process.stdin.isTTY) log("Browser on another computer? After you allow access it shows a page that doesn't load\n(http://127.0.0.1…). That is expected: copy that page's address and paste it here.\n");
    spawn(process.platform === "darwin" ? "open" : "xdg-open", [url], { stdio: "ignore" }).on("error", () => {}).unref();
  }, log);
  const code = back.searchParams.get("code");
  if (!code) throw new AuthError(`sign-in failed: ${back.searchParams.get("error_description") ?? back.searchParams.get("error") ?? "no code came back"}`);
  const tokens = await tokenRequest(tokenUrl, { grant_type: "authorization_code", code, redirect_uri: redirect, client_id: client, code_verifier: verifier, resource: api });
  const store = await load();
  store.servers[api] = { client_id: client, scope: SCOPES, token_url: tokenUrl, tokens };
  await save({ ...store, current: api });
}

export async function logout(api: string) {
  const store = await load();
  if (!store.servers[api]) return;
  delete store.servers[api].tokens;
  await save(store);
}

/** One command at a time: a refresh token works once, and an agent runs several commands together. */
async function locked<T>(f: () => Promise<T>): Promise<T> {
  for (;;) {
    try {
      await mkdir(LOCK);
      break;
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== "EEXIST") throw e;
      const held = await stat(LOCK).catch(() => null);
      if (held && Date.now() - held.mtimeMs > 30_000) await rm(LOCK, { recursive: true, force: true });   // left by one that was killed
      else await new Promise((r) => setTimeout(r, 50));
    }
  }
  try {
    return await f();
  } finally {
    await rm(LOCK, { recursive: true, force: true });
  }
}

const fresh = (t: Tokens) => t.expires_at - 60_000 > Date.now();

/** A valid access token for `api`: INMARGIN_TOKEN when set (an agent's or CI's own), else the stored one, refreshed
 * a minute before it expires. */
export async function token(api: string): Promise<string> {
  if (process.env.INMARGIN_TOKEN) return process.env.INMARGIN_TOKEN;
  const held = (await load()).servers[api]?.tokens;
  if (!held) throw new AuthError(`not signed in to ${api}: ${loginTo(api)}`);
  if (fresh(held)) return held.access_token;
  return locked(async () => {
    const store = await load();   // another command may have refreshed it meanwhile
    const s = store.servers[api];
    if (s?.tokens && fresh(s.tokens)) return s.tokens.access_token;
    const refresh_token = s?.tokens?.refresh_token;
    if (!s || !refresh_token) throw new AuthError(`the session expired: ${loginTo(api)}`);
    const t = await tokenRequest(s.token_url, { grant_type: "refresh_token", refresh_token, client_id: s.client_id, resource: api })
      .catch((e) => { throw e instanceof AuthError ? new AuthError(`the session expired: ${loginTo(api)}`) : e; });
    s.tokens = { ...t, refresh_token: t.refresh_token ?? refresh_token };
    await save(store);
    return s.tokens.access_token;
  });
}
