// A user of its own for a test, signed in through the same OAuth flow the desktop app uses (authorization code with
// PKCE, a sign-up on the way): its tokens, ready for the app's test door (POST /session).
export async function signUp(AUTH: string, API: string): Promise<{ access_token: string; refresh_token?: string; expires_in?: number }> {
  const REDIRECT = "http://127.0.0.1:41719/callback";
  const jar = new Map<string, string>();
  const go = async (url: string, init: RequestInit = {}) => {
    const res = await fetch(url, { ...init, redirect: "manual", headers: { ...init.headers, cookie: [...jar].map(([k, v]) => `${k}=${v}`).join("; ") } });
    for (const c of res.headers.getSetCookie()) { const [kv] = c.split(";"); const i = kv!.indexOf("="); jar.set(kv!.slice(0, i), kv!.slice(i + 1)); }
    return res;
  };
  const b64 = (b: ArrayBuffer | Uint8Array) => Buffer.from(b as ArrayBuffer).toString("base64url");
  const verifier = b64(crypto.getRandomValues(new Uint8Array(32)));
  const challenge = b64(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(verifier)));
  const q = new URLSearchParams({ response_type: "code", client_id: "inmargin-desktop", redirect_uri: REDIRECT, state: "e",
    scope: "openid profile email offline_access check memory:read memory:write", code_challenge: challenge, code_challenge_method: "S256", resource: API });
  let loc = (await go(`${AUTH}/api/auth/oauth2/authorize?${q}`)).headers.get("location") ?? "";
  const form = (o: Record<string, string>) => ({ method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: new URLSearchParams(o) });
  let res = await go(new URL(loc, AUTH).href.replace("/sign-in", "/sign-up"), form({ email: `e2e+${Date.now()}@inmargin.dev`, password: "e2e-password-1", name: "E2E" }));
  loc = res.headers.get("location") ?? "";
  while (loc && !loc.startsWith(REDIRECT)) { res = await go(new URL(loc, AUTH).href); loc = res.headers.get("location") ?? ""; }
  const code = new URL(loc).searchParams.get("code")!;
  const tok = await fetch(`${AUTH}/api/auth/oauth2/token`, form({ grant_type: "authorization_code", code, redirect_uri: REDIRECT, client_id: "inmargin-desktop", code_verifier: verifier, resource: API }));
  return tok.json() as any;
}
