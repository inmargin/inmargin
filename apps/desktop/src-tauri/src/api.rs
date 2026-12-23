// The inmargin API, as this app uses it: check a text, and send what was sent (samples). Samples wait in a file
// (outbox.jsonl) until the server has them, so being offline loses nothing. Each one carries its origin (servers,
// sign-in, account) and goes out only with a session of that origin: switching account, workspace or server never
// sends one person's text to another. Lines without an origin (written before 0.3.2) are kept and never sent.
use crate::{config, dictionary::Term, oauth};
use inmargin_core::{Issue, Sent};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Deserialize, Debug, Clone)]
pub struct CheckResult {
    #[serde(default)]
    pub language: String,
    pub issues: Vec<Issue>,
    pub rewrite: Option<String>,
    #[serde(default)]
    pub tone: Option<String>,
    pub model: String,
    pub took_ms: u64,
    /// Checked with the conversation around it: the answer is for that moment only.
    #[serde(skip)]
    pub in_context: bool,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Reply {
    pub intent: String,
    pub text: String,
}

#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Replies {
    pub replies: Vec<Reply>,
    /// How many of the person's own texts it was made to sound like.
    pub own_texts: u32,
}

/// A mistake that repeats, for the window's first page.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct Pattern {
    pub original: String,
    pub fix: String,
    pub category: String,
    pub count: u32,
}

/// Posts as the session `origin` names, or not at all if another one is current now.
async fn post<T: Serialize, R: for<'de> Deserialize<'de>>(origin: &config::Origin, path: &str, body: &T, timeout: Duration) -> anyhow::Result<R> {
    post_as(&oauth::session_for(origin).await?, path, body, timeout).await
}

async fn post_as<T: Serialize, R: for<'de> Deserialize<'de>>(s: &oauth::Session, path: &str, body: &T, timeout: Duration) -> anyhow::Result<R> {
    anyhow::ensure!(!s.api_url.is_empty(), "no server set");
    answer(oauth::http().post(format!("{}{path}", s.api_url)).bearer_auth(&s.token).json(body).timeout(timeout)).await
}

async fn answer<R: for<'de> Deserialize<'de>>(req: reqwest::RequestBuilder) -> anyhow::Result<R> {
    let res = req.send().await?;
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

pub async fn check(origin: &config::Origin, text: &str, app: &str, language: Option<&str>, context: Option<&str>) -> anyhow::Result<CheckResult> {
    let c = config::load();
    let mut r: CheckResult = post(
        origin,
        "/v1/check",
        &without_nulls(serde_json::json!({ "text": text, "app": app, "language": language, "native_language": c.native_language, "hint_language": c.hint_language, "context": context })),
        Duration::from_secs(20),
    )
    .await?;
    r.in_context = context.is_some();
    Ok(r)
}

/// Answers to a conversation, for the writer to choose from; one, when they said what to say (`intent`).
pub async fn reply(origin: &config::Origin, conversation: &str, intent: Option<&str>, app: &str) -> anyhow::Result<Replies> {
    let c = config::load();
    let body = without_nulls(serde_json::json!({ "conversation": conversation, "intent": intent, "app": app, "native_language": c.native_language }));
    post(origin, "/v1/reply", &body, Duration::from_secs(40)).await
}

/// The mistakes that repeat most.
pub async fn patterns(origin: &config::Origin) -> anyhow::Result<Vec<Pattern>> {
    #[derive(Deserialize)]
    struct Items {
        items: Vec<Pattern>,
    }
    let s = oauth::session_for(origin).await?;
    let r: Items = answer(oauth::http().get(format!("{}/v1/patterns?limit=5&min_count=2&min_days=2&severity=error", s.api_url)).bearer_auth(&s.token).timeout(Duration::from_secs(15))).await?;
    Ok(r.items)
}

pub async fn rewrite(origin: &config::Origin, text: &str, tone: &str) -> anyhow::Result<String> {
    let c = config::load();
    let r: serde_json::Value = post(origin, "/v1/rewrite", &serde_json::json!({ "text": text, "tone": tone, "native_language": c.native_language }), Duration::from_secs(30)).await?;
    Ok(r["text"].as_str().unwrap_or_default().to_string())
}

/// The writer said a suggestion is wrong: kept by the server to improve the checker.
pub async fn feedback(origin: &config::Origin, text: &str, issue: &Issue, kind: &str, language: Option<&str>, app: &str, model: Option<&str>) -> anyhow::Result<()> {
    let issue = serde_json::json!({ "start": issue.start, "end": issue.end, "original": issue.original, "fix": issue.fix, "category": issue.category,
        "severity": issue.severity, "hint": issue.hint, "explanation": issue.explanation });
    let body = without_nulls(serde_json::json!({ "text": text, "issue": issue, "kind": kind, "language": language, "app": app, "model": model }));
    let _: serde_json::Value = post(origin, "/v1/feedback", &body, Duration::from_secs(15)).await?;
    Ok(())
}

/// The writer's dictionary, every term.
pub async fn dictionary(origin: &config::Origin) -> anyhow::Result<Vec<Term>> {
    #[derive(Deserialize)]
    struct Terms {
        items: Vec<Term>,
    }
    let s = oauth::session_for(origin).await?;
    let r: Terms = answer(oauth::http().get(format!("{}/v1/dictionary", s.api_url)).bearer_auth(&s.token).timeout(Duration::from_secs(15))).await?;
    Ok(r.items)
}

pub async fn add_term(origin: &config::Origin, term: &str) -> anyhow::Result<Term> {
    post(origin, "/v1/dictionary", &serde_json::json!({ "term": term }), Duration::from_secs(15)).await
}

#[derive(Serialize, Deserialize, Clone, Debug)]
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

/// A line of the outbox: the sample as the API takes it, and whose it is.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Item {
    #[serde(flatten)]
    sample: Sample,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<config::Origin>,
}

fn outbox() -> std::path::PathBuf {
    config::dir().join("outbox.jsonl")
}

static OUTBOX: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn read(path: &std::path::Path) -> Vec<Item> {
    contents(path).unwrap_or_default().lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// The outbox as it is on disk; no file is an empty outbox, any other failure is an error (never "empty": writing
/// that back would lose what waits).
fn contents(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r,
    }
}

/// A file only its owner can read: what waits is what was written.
fn private(o: &mut std::fs::OpenOptions) -> &mut std::fs::OpenOptions {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}

/// An outbox from before it was private (0.3.1 and earlier made it with the default mode): made private before
/// anything more is written to it.
fn restrict(path: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(m) if m.permissions().mode() & 0o077 != 0 => std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?,
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let _ = path;
    Ok(())
}

/// Replaces the outbox (or another file of ours) in one step: the new one is written beside it, in a file of its own (a new name, created only
/// if nothing is there, private from the start), flushed to disk, then renamed over it. A failure on the way leaves
/// the old one as it was.
pub fn replace(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension(format!("jsonl.{}.tmp", uuid::Uuid::new_v4()));
    let written = (|| {
        let mut f = private(std::fs::OpenOptions::new().write(true).create_new(true)).open(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Keeps a sent text for the memory, as the settings say ("all", "mistakes", "off"), as the sign-in it was captured
/// under (`origin`, taken with the field, not whoever is signed in by now); `flush` delivers it with that sign-in.
pub fn remember(sent: &Sent, app: &str, language: Option<&str>, origin: &config::Origin) -> std::io::Result<()> {
    keep(&outbox(), config::load().memory(), sent, app, language, origin)
}

fn keep(path: &std::path::Path, memory: &str, sent: &Sent, app: &str, language: Option<&str>, origin: &config::Origin) -> std::io::Result<()> {
    let sent = match memory {
        "off" => return Ok(()),
        "mistakes" => match sent.only_mistakes() {
            Some(s) => s,
            None => return Ok(()),
        },
        _ => sent.clone(),
    };
    let item = Item {
        sample: Sample {
            id: uuid::Uuid::new_v4().to_string(), text: sent.text.clone(), app: app.to_string(), language: language.map(String::from),
            source: "typing".into(), captured_at: chrono::Utc::now().to_rfc3339(), issues: sent.issues.clone(),
        },
        origin: Some(origin.clone()),
    };
    append(path, &item)
}

fn append(path: &std::path::Path, item: &Item) -> std::io::Result<()> {
    use std::io::Write;
    let line = format!("{}\n", serde_json::to_string(item)?);
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    restrict(path)?;
    let mut f = private(std::fs::OpenOptions::new().create(true).append(true)).open(path)?;
    f.write_all(line.as_bytes())?;
    f.sync_data()
}

/// What may go out with this session: its own items, oldest first.
fn deliverable(items: Vec<Item>, now: &config::Origin) -> Vec<Item> {
    items.into_iter().filter(|i| i.origin.as_ref().is_some_and(|o| o.delivers_with(now))).collect()
}

/// Takes the delivered ids out of the outbox, keeping everything else: other origins', those without one, and what
/// was added while sending.
fn drop_sent(path: &std::path::Path, sent: &[String]) -> std::io::Result<()> {
    if sent.is_empty() {
        return Ok(());
    }
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let keep: String = contents(path)?
        .lines()
        .filter(|l| serde_json::from_str::<Item>(l).map(|i| !sent.contains(&i.sample.id)).unwrap_or(true))
        .map(|l| format!("{l}\n"))
        .collect();
    replace(path, &keep)
}

/// Items kept under this sign-in before its account was confirmed get it now, so they can follow the account into a
/// later sign-in.
fn confirm(path: &std::path::Path, now: &config::Origin) -> std::io::Result<()> {
    let Some(account) = &now.account else { return Ok(()) };
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut changed = false;
    let lines: String = contents(path)?
        .lines()
        .map(|l| match serde_json::from_str::<Item>(l) {
            Ok(mut i) if i.origin.as_ref().is_some_and(|o| o.account.is_none() && o.session == now.session && o.delivers_with(now)) => {
                i.origin.as_mut().unwrap().account = Some(account.clone());
                changed = true;
                format!("{}\n", serde_json::to_string(&i).unwrap_or_default())
            }
            _ => format!("{l}\n"),
        })
        .collect();
    if changed {
        replace(path, &lines)?;
    }
    Ok(())
}

/// Whether the server refused a sample itself, not this moment or this sign-in.
fn refused(e: &str) -> bool {
    ["400 ", "413 ", "422 "].iter().any(|s| e.starts_with(s))
}

/// Sends what waits in the outbox for the current session (one session for the whole run: its token, its API, its
/// origin); what fails stays for next time. Returns how many were delivered.
pub async fn flush() -> usize {
    let pending = { let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner); read(&outbox()) };
    if !pending.iter().any(|i| i.origin.is_some()) {
        return 0;
    }
    // Who this session is must be known first: text kept under an earlier sign-in goes out only to the same account.
    let s = match oauth::learn_account().await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("outbox: {e}");
            return 0;
        }
    };
    if let Err(e) = confirm(&outbox(), &s.origin) {
        eprintln!("outbox: {e}");
    }
    let mut sent = Vec::new();
    for i in deliverable(pending, &s.origin) {
        match post_as::<_, serde_json::Value>(&s, "/v1/samples", &i.sample, Duration::from_secs(20)).await {
            Ok(_) => sent.push(i.sample.id),
            Err(e) => {
                eprintln!("outbox: {e}");
                // Refused for what it is (too long): kept, and the others still go. Anything else would fail them too.
                if !refused(&e.to_string()) {
                    break;
                }
            }
        }
    }
    // Delivered but still listed (the file couldn't be rewritten): sent again next time, which the server takes as
    // the same sample (the id is the item's).
    if let Err(e) = drop_sent(&outbox(), &sent) {
        eprintln!("outbox: {e}");
    }
    sent.len()
}

/// How many wait to go out with the current sign-in.
pub fn pending() -> usize {
    let Some(now) = config::load().origin() else { return 0 };
    let _g = OUTBOX.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    deliverable(read(&outbox()), &now).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use config::{Account, Origin};

    fn origin(session: &str, who: Option<&str>) -> Origin {
        Origin { auth_url: "a".into(), api_url: "b".into(), session: session.into(), account: who.map(|w| Account { subject: w.into(), workspace: format!("ws-{w}") }) }
    }

    fn item(id: &str, o: Option<Origin>) -> Item {
        Item { sample: Sample { id: id.into(), text: "t".into(), app: "x".into(), language: None, source: "typing".into(), captured_at: "2026-01-01T00:00:00Z".into(), issues: None }, origin: o }
    }

    #[test]
    fn only_a_refused_sample_lets_the_others_go() {
        assert!(refused("400 Bad Request: too_big") && refused("413 Payload Too Large: "));
        assert!(!refused("401 Unauthorized: ") && !refused("503 Service Unavailable: ") && !refused("error sending request"));
    }

    #[test]
    fn each_text_goes_out_only_as_its_writer() {
        let dir = std::env::temp_dir().join(format!("inmargin-outbox-{}", uuid::Uuid::new_v4()));
        let path = dir.join("outbox.jsonl");
        append(&path, &item("ana-1", Some(origin("s1", Some("ana"))))).unwrap();
        append(&path, &item("ana-early", Some(origin("s1", None)))).unwrap();   // before /v1/me answered
        append(&path, &item("bia-1", Some(origin("s2", Some("bia"))))).unwrap();
        // A line from before origins: kept, never sent.
        std::fs::write(&path, format!("{}{}\n", std::fs::read_to_string(&path).unwrap(), r#"{"id":"legacy","text":"t","app":"x","source":"typing","captured_at":"2026-01-01T00:00:00Z","issues":null}"#)).unwrap();

        // Bia signed in now: only hers.
        let bia = origin("s2", Some("bia"));
        let ids: Vec<String> = deliverable(read(&path), &bia).into_iter().map(|i| i.sample.id).collect();
        assert_eq!(ids, ["bia-1"]);
        drop_sent(&path, &ids).unwrap();

        // Ana back, signed in again (a new session): her confirmed items, not the unconfirmed one of the old session.
        let ana = origin("s3", Some("ana"));
        let ids: Vec<String> = deliverable(read(&path), &ana).into_iter().map(|i| i.sample.id).collect();
        assert_eq!(ids, ["ana-1"]);
        // Bia's session confirming itself doesn't claim Ana's unconfirmed item.
        confirm(&path, &bia).unwrap();
        assert!(read(&path).iter().any(|i| i.sample.id == "ana-early" && i.origin.as_ref().unwrap().account.is_none()));
        // Her first session again (same sign-in id): both.
        assert_eq!(deliverable(read(&path), &origin("s1", Some("ana"))).len(), 2);

        // Once her first session learns who it is, the early item follows her account too.
        confirm(&path, &origin("s1", Some("ana"))).unwrap();
        assert_eq!(deliverable(read(&path), &ana).len(), 2);

        let left: Vec<String> = read(&path).into_iter().map(|i| i.sample.id).collect();
        assert_eq!(left, ["ana-1", "ana-early", "legacy"]);
        assert!(read(&path).iter().any(|i| i.sample.id == "legacy" && i.origin.is_none()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_text_belongs_to_the_session_it_was_captured_under() {
        let dir = std::env::temp_dir().join(format!("inmargin-outbox-{}", uuid::Uuid::new_v4()));
        let path = dir.join("outbox.jsonl");
        let (ana, bia) = (origin("s1", Some("ana")), origin("s2", Some("bia")));
        // Captured under Ana's session; Bia signed in before it was written down.
        let sent = Sent { text: "see you tomorrow at the office".into(), issues: None };
        keep(&path, "all", &sent, "x", None, &ana).unwrap();
        assert!(deliverable(read(&path), &bia).is_empty());
        assert_eq!(deliverable(read(&path), &ana).len(), 1);
        keep(&path, "off", &sent, "x", None, &ana).unwrap();
        assert_eq!(read(&path).len(), 1, "memory off keeps nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_failed_rewrite_keeps_the_outbox_as_it_was() {
        let dir = std::env::temp_dir().join(format!("inmargin-outbox-{}", uuid::Uuid::new_v4()));
        let path = dir.join("outbox.jsonl");
        let ana = origin("s1", Some("ana"));
        append(&path, &item("a", Some(ana.clone()))).unwrap();
        append(&path, &item("b", Some(ana.clone()))).unwrap();
        let before = std::fs::read_to_string(&path).unwrap();
        // The replacement can't be written (its folder takes no new file): an error, and nothing lost.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
            assert!(drop_sent(&path, &["a".into()]).is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        drop_sent(&path, &["a".into()]).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no temporary file left");
        let left: Vec<String> = read(&path).into_iter().map(|i| i.sample.id).collect();
        assert_eq!(left, ["b"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn an_old_readable_outbox_is_made_private_before_more_is_written() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("inmargin-outbox-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("outbox.jsonl");
        std::fs::write(&path, "").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        append(&path, &item("x", Some(origin("s", Some("ana"))))).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_the_api_gets_has_no_origin() {
        let v = serde_json::to_value(&item("x", Some(origin("s", Some("ana"))))).unwrap();
        assert!(v.get("origin").is_some());
        let v = serde_json::to_value(&item("x", Some(origin("s", Some("ana")))).sample).unwrap();
        assert!(v.get("origin").is_none() && v.get("id").is_some());
    }
}
