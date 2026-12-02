// The inmargin API, as this app uses it: check a text, and send what was sent (samples). Samples wait in a file
// (outbox.jsonl) until the server has them, so being offline or signed out loses nothing.
use crate::{config, oauth};
use inmargin_core::{Issue, Sent};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Deserialize, Debug, Clone)]
pub struct CheckResult {
    #[serde(default)]
    pub language: String,
    pub issues: Vec<Issue>,
    pub rewrite: Option<String>,
    pub model: String,
    pub took_ms: u64,
}

fn base() -> anyhow::Result<String> {
    let c = config::load();
    anyhow::ensure!(!c.api_url.is_empty(), "no server set");
    Ok(c.api_url.trim_end_matches('/').to_string())
}

async fn post<T: Serialize, R: for<'de> Deserialize<'de>>(path: &str, body: &T, timeout: Duration) -> anyhow::Result<R> {
    let res = oauth::http()
        .post(format!("{}{path}", base()?))
        .bearer_auth(oauth::token().await?)
        .json(body)
        .timeout(timeout)
        .send()
        .await?;
    if !res.status().is_success() {
        let status = res.status();
        let text = res.text().await.unwrap_or_default();
        anyhow::bail!("{status}: {}", text.chars().take(200).collect::<String>());
    }
    Ok(res.json().await?)
}

/// Unknown fields are left out rather than sent as null (a language the device couldn't tell).
fn without_nulls(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(o) = v.as_object_mut() {
        o.retain(|_, x| !x.is_null());
    }
    v
}

pub async fn check(text: &str, app: &str, language: Option<&str>) -> anyhow::Result<CheckResult> {
    let c = config::load();
    post(
        "/v1/check",
        &without_nulls(serde_json::json!({ "text": text, "app": app, "language": language, "native_language": c.native_language, "hint_language": c.hint_language })),
        Duration::from_secs(30),
    )
    .await
}

pub async fn rewrite(text: &str, tone: &str) -> anyhow::Result<String> {
    let c = config::load();
    let r: serde_json::Value = post("/v1/rewrite", &serde_json::json!({ "text": text, "tone": tone, "native_language": c.native_language }), Duration::from_secs(30)).await?;
    Ok(r["text"].as_str().unwrap_or_default().to_string())
}

/// The writer said a suggestion is wrong: kept by the server to improve the checker.
pub async fn feedback(text: &str, issue: &Issue, kind: &str, language: Option<&str>, app: &str, model: Option<&str>) -> anyhow::Result<()> {
    let issue = serde_json::json!({ "start": issue.start, "end": issue.end, "original": issue.original, "fix": issue.fix, "category": issue.category,
        "severity": issue.severity, "hint": issue.hint, "explanation": issue.explanation });
    let body = without_nulls(serde_json::json!({ "text": text, "issue": issue, "kind": kind, "language": language, "app": app, "model": model }));
    let _: serde_json::Value = post("/v1/feedback", &body, Duration::from_secs(15)).await?;
    Ok(())
}

#[derive(Serialize, Deserialize, Clone)]
struct Sample {
    id: String,
    text: String,
    app: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    source: String,
    captured_at: String,
    issues: Option<Vec<Issue>>,
}

fn outbox() -> std::path::PathBuf {
    config::dir().join("outbox.jsonl")
}

static OUTBOX: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Keeps a sent text for the memory, as the settings say ("all", "mistakes", "off"); `flush` delivers it.
pub fn remember(sent: &Sent, app: &str, language: Option<&str>) {
    let sent = match config::load().memory() {
        "off" => return,
        "mistakes" => match sent.only_mistakes() {
            Some(s) => s,
            None => return,
        },
        _ => sent.clone(),
    };
    let s = Sample {
        id: uuid::Uuid::new_v4().to_string(), text: sent.text.clone(), app: app.to_string(), language: language.map(String::from), source: "typing".into(),
        captured_at: chrono::Utc::now().to_rfc3339(), issues: sent.issues.clone(),
    };
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::create_dir_all(config::dir());
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(outbox()) {
        let _ = writeln!(f, "{}", serde_json::to_string(&s).unwrap_or_default());
    }
}

/// Sends what waits in the outbox; what fails stays for next time. Returns how many were delivered.
pub async fn flush() -> usize {
    let pending: Vec<Sample> = {
        let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        std::fs::read_to_string(outbox()).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    };
    if pending.is_empty() {
        return 0;
    }
    let mut sent_ids = Vec::new();
    for s in &pending {
        match post::<_, serde_json::Value>("/v1/samples", s, Duration::from_secs(20)).await {
            Ok(_) => sent_ids.push(s.id.clone()),
            Err(e) => {
                eprintln!("outbox: {e}");
                break;
            }
        }
    }
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Keep what is still pending, and anything added while sending.
    let now: Vec<String> = std::fs::read_to_string(outbox()).unwrap_or_default().lines().map(String::from).collect();
    let keep: Vec<&String> = now
        .iter()
        .filter(|l| serde_json::from_str::<Sample>(l).map(|s| !sent_ids.contains(&s.id)).unwrap_or(false))
        .collect();
    let _ = std::fs::write(outbox(), keep.iter().map(|l| format!("{l}\n")).collect::<String>());
    sent_ids.len()
}

pub fn pending() -> usize {
    std::fs::read_to_string(outbox()).map(|s| s.lines().count()).unwrap_or(0)
}
