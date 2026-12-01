// Signing in: OAuth 2.1 authorization code + PKCE against the inmargin identity provider, as the first-party public
// client "inmargin-desktop". The person signs in in their browser; the redirect comes back to a loopback port this app
// listens on only while the sign-in is in flight. The API's URL is the tokens' audience.
use crate::config::{self, Config};
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::time::Duration;

pub const CLIENT_ID: &str = "inmargin-desktop";
const PORT: u16 = 41719;
const SCOPE: &str = "openid profile email offline_access check memory:read memory:write";

/// Refresh tokens rotate: two refreshes at once would burn one.
static REFRESH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Deserialize)]
struct Metadata {
    authorization_endpoint: String,
    token_endpoint: String,
    userinfo_endpoint: Option<String>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
    id_token: Option<String>,
}

pub fn http() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(30)).build().expect("http client")
}

fn random(n: usize) -> String {
    let bytes: Vec<u8> = (0..n).map(|_| rand::random::<u8>()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn redirect() -> String {
    format!("http://127.0.0.1:{PORT}/callback")
}

async fn metadata(c: &Config) -> anyhow::Result<Metadata> {
    let url = format!("{}/.well-known/oauth-authorization-server", c.auth_url.trim_end_matches('/'));
    Ok(http().get(url).send().await?.error_for_status()?.json().await?)
}

fn resource(c: &Config) -> String {
    c.api_url.trim_end_matches('/').to_string()
}

/// The email in an id token (no need to verify it: it only labels the account in the settings).
fn email_of(id_token: &str) -> Option<String> {
    let payload = id_token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice::<serde_json::Value>(&bytes).ok()?.get("email")?.as_str().map(String::from)
}

fn store(c: &mut Config, t: Tokens) {
    c.access_token = Some(t.access_token);
    if t.refresh_token.is_some() {
        c.refresh_token = t.refresh_token;
    }
    c.expires_at = Some(chrono::Utc::now().timestamp() + t.expires_in.unwrap_or(3600));
    if let Some(e) = t.id_token.as_deref().and_then(email_of) {
        c.email = Some(e);
    }
}

/// Signs in: opens the browser, waits (up to 5 min) for the redirect, exchanges the code.
pub async fn sign_in(open: impl Fn(&str)) -> anyhow::Result<()> {
    let mut c = config::load();
    anyhow::ensure!(!c.auth_url.is_empty() && !c.api_url.is_empty(), "set the server's addresses first");
    let m = metadata(&c).await?;
    let (state, verifier) = (random(16), random(48));
    let challenge = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let mut url = url::Url::parse(&m.authorization_endpoint)?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", &redirect())
        .append_pair("scope", SCOPE)
        .append_pair("state", &state)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("resource", &resource(&c));
    let server = tiny_http::Server::http(("127.0.0.1", PORT)).map_err(|e| anyhow::anyhow!("port {PORT}: {e}"))?;
    open(url.as_str());
    let want = state.clone();
    let code = tokio::task::spawn_blocking(move || -> anyhow::Result<String> {
        let deadline = std::time::Instant::now() + Duration::from_secs(300);
        while std::time::Instant::now() < deadline {
            let Some(req) = server.recv_timeout(Duration::from_secs(1))? else { continue };
            let u = url::Url::parse(&format!("http://127.0.0.1{}", req.url()))?;
            if u.path() != "/callback" {
                let _ = req.respond(tiny_http::Response::empty(404));
                continue;
            }
            let q: std::collections::HashMap<_, _> = u.query_pairs().into_owned().collect();
            let ok = q.get("state") == Some(&want) && q.contains_key("code");
            let web = crate::config::load().web_url();
            let page = if ok {
                format!("<h1>You're signed in</h1><p>InMargin now reads along wherever you write. What you send builds your writing memory.</p>\
                         <p><a class=go href=\"{web}\">Open the web app</a></p><p class=muted>Or close this tab and go back to writing.</p>")
            } else {
                "<h1>Sign-in didn't finish</h1><p>Try again from InMargin's menu.</p>".to_string()
            };
            let html = format!("<!doctype html><meta charset=utf-8><meta name=viewport content=\"width=device-width\"><meta name=color-scheme content=\"light dark\"><title>InMargin</title>\
                <style>:root{{--paper:#fbfbfc;--ink:#1f2a44;--muted:#6b7385;--rule:rgba(217,58,73,.55)}}@media(prefers-color-scheme:dark){{:root{{--paper:#16181d;--ink:#e9ecf2;--muted:#9aa2b2;--rule:rgba(255,107,120,.5)}}}}\
                body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--paper);color:var(--ink);font:15px/1.5 -apple-system,system-ui,'Segoe UI',sans-serif}}\
                main{{max-width:380px;border-left:1.5px solid var(--rule);padding:4px 0 4px 28px}}h1{{font:600 26px/1.2 ui-serif,'New York',Georgia,serif;margin:0 0 14px}}\
                .w{{font:600 17px ui-serif,'New York',Georgia,serif;color:var(--muted);margin:0 0 22px}}a.go{{display:inline-block;background:var(--ink);color:var(--paper);padding:10px 16px;border-radius:8px;text-decoration:none;font-weight:500}}.muted{{color:var(--muted);font-size:13px}}</style>\
                <main><p class=w>InMargin</p>{page}</main>");
            let _ = req.respond(tiny_http::Response::from_string(html).with_header("content-type: text/html; charset=utf-8".parse::<tiny_http::Header>().unwrap()));
            anyhow::ensure!(ok, "{}", q.get("error_description").or(q.get("error")).cloned().unwrap_or("no code".into()));
            return Ok(q["code"].clone());
        }
        anyhow::bail!("sign-in timed out")
    })
    .await??;
    let t: Tokens = http()
        .post(&m.token_endpoint)
        .form(&[
            ("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &redirect()), ("client_id", CLIENT_ID),
            ("code_verifier", &verifier), ("resource", &resource(&c)),
        ])
        .send().await?.error_for_status()?.json().await?;
    c = config::load();
    store(&mut c, t);
    config::save(&c)?;
    learn_email().await;
    Ok(())
}

/// Who is signed in, for the settings: the id token doesn't carry the email, the userinfo endpoint does. Asked once,
/// then kept with the tokens.
async fn learn_email() {
    let c = config::load();
    let (Some(t), None) = (c.access_token.clone(), c.email.as_ref()) else { return };
    let Ok(m) = metadata(&c).await else { return };
    let Some(url) = m.userinfo_endpoint else { return };
    let Ok(res) = http().get(&url).bearer_auth(&t).send().await else { return };
    let Ok(v) = res.json::<serde_json::Value>().await else { return };
    if let Some(e) = v.get("email").and_then(|e| e.as_str()) {
        let mut c = config::load();
        c.email = Some(e.to_string());
        let _ = config::save(&c);
    }
}

/// A valid access token, refreshed when it is about to expire.
pub async fn token() -> anyhow::Result<String> {
    let c = config::load();
    let now = chrono::Utc::now().timestamp();
    if let (Some(t), Some(exp)) = (&c.access_token, c.expires_at) {
        if exp - 60 > now {
            if c.email.is_none() {
                tokio::spawn(learn_email());
            }
            return Ok(t.clone());
        }
    }
    let _g = REFRESH.lock().await;
    let mut c = config::load();
    if let (Some(t), Some(exp)) = (&c.access_token, c.expires_at) {
        if exp - 60 > now {
            return Ok(t.clone());
        }
    }
    let Some(refresh) = c.refresh_token.clone() else { anyhow::bail!("not signed in") };
    let m = metadata(&c).await?;
    let res = http()
        .post(&m.token_endpoint)
        .form(&[("grant_type", "refresh_token"), ("refresh_token", &refresh), ("client_id", CLIENT_ID), ("resource", &resource(&c))])
        .send().await?;
    if res.status() == reqwest::StatusCode::BAD_REQUEST || res.status() == reqwest::StatusCode::UNAUTHORIZED {
        c.access_token = None;
        c.refresh_token = None;
        config::save(&c)?;
        anyhow::bail!("signed out: sign in again");
    }
    let t: Tokens = res.error_for_status()?.json().await?;
    store(&mut c, t);
    config::save(&c)?;
    Ok(c.access_token.unwrap_or_default())
}

pub fn sign_out() -> anyhow::Result<()> {
    let mut c = config::load();
    c.access_token = None;
    c.refresh_token = None;
    c.expires_at = None;
    c.email = None;
    config::save(&c)
}
