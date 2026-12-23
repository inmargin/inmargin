// InMargin for the Mac: a menu-bar app. It follows the text field you type in (engine.rs), underlines what the
// server found in a click-through overlay, shows a hint card on hover, and a badge with the count at the field's
// corner that opens the panel (every issue, and the rewrite). Settings: sign-in, languages, excluded apps.
mod api;
mod config;
mod debug;
mod dictionary;
mod engine;
mod i18n;
mod oauth;
mod tray;
mod update;

use engine::{Card, CardMode, Shared};
use inmargin_ax as ax;
use serde::Serialize;
use std::time::Duration;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_opener::OpenerExt;

// The Mac's menu bar takes a template (black, tinted by the system); Windows' tray shows the icon as it is.
#[cfg(target_os = "macos")]
const TRAY: &[u8] = include_bytes!("../icons/tray.png");
#[cfg(target_os = "macos")]
const TRAY_PAUSED: &[u8] = include_bytes!("../icons/tray-paused.png");
#[cfg(not(target_os = "macos"))]
const TRAY: &[u8] = include_bytes!("../icons/128x128.png");
#[cfg(not(target_os = "macos"))]
const TRAY_PAUSED: &[u8] = include_bytes!("../icons/tray-paused-color.png");

/// The menu's pause item, to say "Resume" while paused.
static PAUSE_ITEM: std::sync::OnceLock<MenuItem<tauri::Wry>> = std::sync::OnceLock::new();

/// The menu's update line: "Check for updates", or the newer version to install.
static UPDATE_ITEM: std::sync::OnceLock<MenuItem<tauri::Wry>> = std::sync::OnceLock::new();

/// The menu says whether a newer version is there.
pub fn show_update(_app: &AppHandle, version: Option<&str>) {
    if let Some(item) = UPDATE_ITEM.get() {
        let _ = item.set_text(match version {
            Some(v) => i18n::tf("m_update_to", &[("version", v)]),
            None => i18n::t("m_update"),
        });
        let _ = item.set_enabled(true);
    }
}

pub fn show_update_progress(_app: &AppHandle, _version: &str) {
    if let Some(item) = UPDATE_ITEM.get() {
        let _ = item.set_text(i18n::t("s_updating"));
        let _ = item.set_enabled(false);
    }
}

/// The menu's first line: who is signed in (not clickable).
static ACCOUNT_ITEM: std::sync::OnceLock<MenuItem<tauri::Wry>> = std::sync::OnceLock::new();

/// Who is signed in, on the menu's first line; set only when it changes.
pub fn show_account(c: &config::Config) {
    static SHOWN: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let signed_in = c.refresh_token.is_some() || c.access_token.is_some();
    let text = match (signed_in, c.email.as_deref()) {
        (false, _) => i18n::t("m_not_signed"),
        (true, Some(e)) => i18n::tf("w_signed", &[("email", e)]),
        (true, None) => i18n::t("m_signed"),
    };
    // Not held while the menu changes: that waits for the main thread, which may be here too.
    let changed = {
        let mut shown = SHOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        std::mem::replace(&mut *shown, text.clone()) != text
    };
    if let Some(item) = ACCOUNT_ITEM.get().filter(|_| changed) {
        let _ = item.set_text(&text);
    }
}

/// The menu bar says whether InMargin is reading: its icon (a pause sign instead of the margin rule), the tooltip and
/// the menu item.
pub fn show_paused(app: &AppHandle, paused: bool) {
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(icon) = Image::from_bytes(if paused { TRAY_PAUSED } else { TRAY }) {
            let _ = tray.set_icon(Some(icon));
            let _ = tray.set_icon_as_template(true);
        }
        let _ = tray.set_tooltip(Some(if paused { format!("{}: {}", config::NAME, i18n::t("s_paused")) } else { config::NAME.to_string() }));
    }
    if let Some(item) = PAUSE_ITEM.get() {
        let _ = item.set_text(if paused { i18n::t("m_resume") } else { i18n::t("m_pause") });
    }
}

/// The menu's other lines, which only change with the language.
static WORDS: std::sync::OnceLock<[(MenuItem<tauri::Wry>, &str); 4]> = std::sync::OnceLock::new();

/// The menu in the language the settings say.
fn relabel(app: &AppHandle) {
    let c = config::load();
    i18n::pick(&c.ui_language);
    for (item, key) in WORDS.get().into_iter().flatten() {
        let _ = item.set_text(i18n::t(key));
    }
    show_update(app, update::available().as_deref());
    show_paused(app, c.paused);
    show_account(&c);
    let _ = app.emit("settings", ());
}

/// ⌃⌥ and: I opens the issue at the caret (or goes to the next), → and ← move between issues, ↩ applies the fix (with
/// a hint first, it shows the answer, then applies it), ⌫ ignores it.
const SHORTCUTS: [(&str, tauri_plugin_global_shortcut::Code); 5] = {
    use tauri_plugin_global_shortcut::Code;
    [("open", Code::KeyI), ("next", Code::ArrowRight), ("prev", Code::ArrowLeft), ("primary", Code::Enter), ("ignore", Code::Backspace)]
};

#[derive(Serialize)]
pub struct View {
    version: String,
    update: Option<String>,
    app: &'static str,
    name: &'static str,
    dev: bool,
    trusted: bool,
    signed_in: bool,
    email: Option<String>,
    paused: bool,
    launch_at_login: bool,
    remember: bool,
    memory: String,
    mode: String,
    check: String,
    margo: bool,
    ui_language: String,
    locale: &'static str,
    /// Reading the conversation around a field works on this system.
    can_read_around: bool,
    context_apps: Vec<String>,
    reply: bool,
    onboarded: bool,
    api_url: String,
    auth_url: String,
    native_language: String,
    hint_language: String,
    excluded: Vec<String>,
    excluded_sites: Vec<String>,
    /// The same, as people write them ("münchen.de"), to show.
    excluded_site_names: Vec<String>,
    idle_reason: String,
    last_error: Option<String>,
    last_check: Option<(String, u64)>,
    focused: Option<String>,
    /// How many things there are to see in the field.
    open: usize,
    /// The app they were in.
    front: Option<Front>,
    sent: usize,
    pending: usize,
}

#[derive(Serialize)]
struct Front {
    id: String,
    name: String,
    excluded: bool,
}

pub fn view(state: &Shared) -> View {
    let c = config::load();
    let memory = c.memory().to_string();
    let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let front = s.front.as_ref().map(|(_, id, name)| Front { excluded: c.excluded.contains(id), id: id.clone(), name: name.clone() });
    View {
        front, open: s.current.as_ref().map_or(0, |c| c.field.open_issues().count()),
        version: env!("CARGO_PKG_VERSION").to_string(), update: update::available(),
        app: config::APP, name: config::NAME, dev: config::DEV, trusted: s.trusted, signed_in: c.refresh_token.is_some() || c.access_token.is_some(),
        email: c.email, paused: c.paused, launch_at_login: c.launch_at_login, remember: c.remember, memory,
        mode: c.mode, check: c.check, margo: c.margo, ui_language: c.ui_language, locale: i18n::locale(), can_read_around: cfg!(target_os = "macos"),
        context_apps: c.context_apps.into_keys().collect(), reply: c.reply, onboarded: c.onboarded, api_url: c.api_url, auth_url: c.auth_url,
        native_language: c.native_language, hint_language: c.hint_language, excluded: c.excluded, excluded_site_names: c.excluded_sites.iter().map(|s| inmargin_core::site::shown(s)).collect(), excluded_sites: c.excluded_sites,
        idle_reason: s.idle_reason.clone(), last_error: s.last_error.clone(), last_check: s.last_check.clone(),
        focused: s.current.as_ref().map(|c| ax::name_of(c.focus.pid)), sent: s.sent, pending: api::pending(),
    }
}

#[tauri::command]
fn get_state(state: State<Shared>) -> View {
    view(&state)
}

#[derive(serde::Deserialize, Default)]
pub struct Settings {
    api_url: Option<String>,
    auth_url: Option<String>,
    native_language: Option<String>,
    hint_language: Option<String>,
    excluded: Option<Vec<String>>,
    excluded_sites: Option<Vec<String>>,
    paused: Option<bool>,
    launch_at_login: Option<bool>,
    remember: Option<bool>,
    memory: Option<String>,
    target_language: Option<String>,
    mode: Option<String>,
    check: Option<String>,
    margo: Option<bool>,
    ui_language: Option<String>,
    reply: Option<bool>,
    context_apps: Option<std::collections::BTreeMap<String, String>>,
}

pub fn save(s: Settings) -> Result<(), String> {
    config::update(|c| apply(c, s)).map_err(|e| e.to_string())
}

fn apply(c: &mut config::Config, s: Settings) {
    let server_changed = s.api_url.as_ref().is_some_and(|u| *u != c.api_url) || s.auth_url.as_ref().is_some_and(|u| *u != c.auth_url);
    if let Some(v) = s.api_url { c.api_url = v.trim().trim_end_matches('/').into(); }
    if let Some(v) = s.auth_url { c.auth_url = v.trim().trim_end_matches('/').into(); }
    if let Some(v) = s.native_language { c.native_language = v; }
    if let Some(v) = s.hint_language { c.hint_language = v; }
    if let Some(v) = s.excluded { c.excluded = v.into_iter().map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect(); }
    if let Some(v) = s.excluded_sites {
        c.excluded_sites.clear();
        for site in v { c.exclude_site(&site); }
    }
    if let Some(v) = s.paused { c.paused = v; }
    if let Some(v) = s.launch_at_login { c.launch_at_login = v; }
    if let Some(v) = s.remember { c.remember = v; }
    if let Some(v) = s.memory.filter(|m| ["all", "mistakes", "off"].contains(&m.as_str())) {
        c.remember = v != "off";
        c.memory = v;
    }
    if let Some(v) = s.target_language { c.target_language = v; }
    if let Some(v) = s.mode.filter(|m| ["fix", "hint", "auto"].contains(&m.as_str())) { c.mode = v; }
    if let Some(v) = s.check.filter(|m| ["pause", "later", "shortcut"].contains(&m.as_str())) { c.check = v; }
    if let Some(v) = s.margo { c.margo = v; }
    if let Some(v) = s.ui_language.filter(|l| ["", "en", "pt", "es"].contains(&l.as_str())) { c.ui_language = v; }
    if let Some(v) = s.reply { c.reply = v; }
    if let Some(v) = s.context_apps { c.context_apps = v; }
    // Tokens of one server mean nothing to another.
    if server_changed {
        c.sign_out();
    }
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let login = settings.launch_at_login;
    let language = settings.ui_language.is_some();
    save(settings)?;
    if language {
        relabel(&app);
    } else {
        let _ = app.emit("settings", ());
    }
    login.map_or(Ok(()), |on| open_at_login(&app, on))
}

/// The system's login item, as the setting says.
fn open_at_login(app: &AppHandle, on: bool) -> Result<(), String> {
    let a = app.autolaunch();
    if a.is_enabled().unwrap_or(false) == on {
        return Ok(());
    }
    if on { a.enable() } else { a.disable() }.map_err(|e| format!("couldn't change the login item: {e}"))
}

#[tauri::command]
async fn sign_in(app: AppHandle) -> Result<(), String> {
    let opener = app.clone();
    oauth::sign_in(move |url| {
        let _ = opener.opener().open_url(url, None::<&str>);
    })
    .await
    .map_err(|e| e.to_string())?;
    api::flush().await;
    Ok(())
}

/// Installs the newer version (and restarts), or says it is up to date.
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    update::install(app).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<String>, String> {
    update::check(&app).await.map_err(|e| e.to_string())?;
    Ok(update::available())
}

#[tauri::command]
fn sign_out() -> Result<(), String> {
    oauth::sign_out().map_err(|e| e.to_string())
}

#[tauri::command]
fn request_permission(app: AppHandle) {
    ax::prompt_trust();
    #[cfg(target_os = "macos")]
    let _ = app.opener().open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility", None::<&str>);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// What the writer did on the card: reveal the fix, apply it, dismiss the issue, or add its words to the dictionary.
pub fn act(app: &AppHandle, state: &Shared, n: usize, action: &str) -> Result<(), String> {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // Working through the issues with a pinned card (a click, the shortcuts): after one, on to the next.
    let pinned = s.card.as_ref().is_some_and(|k| k.pinned && k.mode == CardMode::Issue);
    let c = s.current.as_mut().ok_or("no field")?;
    anyhow_issue(c.field.issues().len(), n)?;
    match action {
        "reveal" => {
            c.field.reveal(n);
            drop(s);
            refocus_current(state);
        }
        "report" => {
            // The writer says the suggestion is wrong: it goes, and the server keeps it as a signal.
            let issue = c.field.issues()[n].clone();
            let (text, language, app, origin) = (c.field.text().to_string(), c.language.clone(), c.focus.bundle.clone(), c.origin.clone());
            let model = s.last_check.as_ref().map(|(m, _)| m.clone());
            let c = s.current.as_mut().ok_or("no field")?;
            c.field.dismiss(n);
            s.card = None;
            drop(s);
            tauri::async_runtime::spawn(async move {
                if let Err(e) = api::feedback(&origin, &text, &issue, "wrong", language.as_deref(), &app, model.as_deref()).await {
                    eprintln!("feedback: {e}");
                }
            });
            refocus_current(state);
        }
        "dismiss" => {
            c.field.dismiss(n);
            s.card = None;
            drop(s);
            refocus_current(state);
        }
        "dictionary" => {
            let term = inmargin_core::dictionary::term_of(&c.field.issues()[n]).ok_or("not a name or a term")?;
            let origin = c.origin.clone();
            drop(s);
            tauri::async_runtime::block_on(dictionary::add(state, &origin, &term)).map_err(|e| e.to_string())?;
            refocus_current(state);
        }
        "undo" => {
            // A fix made by itself: the words as they were written, and not marked again.
            let (start, end, fix, original) = c.field.undo_of(n).ok_or("that fix is gone")?;
            let (el, pid, id) = (c.el.clone(), c.focus.pid, c.focus.id);
            // Its own words, to find it again: an answer that comes meanwhile lists the issues anew.
            let i = c.field.issues()[n].clone();
            one_at_a_time(&s)?;
            s.card = None;
            s.applying = true;
            drop(s);
            refocus(pid);
            let done = el.replace(start, end, &fix, &original);
            let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            s.applying = false;
            if done.is_ok() {
                if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
                    if let Some(n) = c.field.at(i.start, i.end, &i.fix) {
                        c.field.undo(n);
                    }
                }
            }
            drop(s);
            done.map_err(|e| format!("{} didn't take the change ({e})", ax::bundle_of(pid)))?;
        }
        "accept" => {
            // Written into the field first; the issue counts as applied only once the field took it.
            let (start, end, original, fix) = c.field.fix_of(n).ok_or("that issue is gone")?;
            drop(s);
            write_fixes(app, state, vec![(start, end, original, fix)])?;
        }
        _ => return Err(format!("unknown action {action}")),
    }
    if pinned && action != "reveal" {
        // Give the engine a tick to place the issues in the changed text first.
        std::thread::sleep(Duration::from_millis(150));
        engine::nav(state, 0);
    }
    engine::paint(app, state);
    Ok(())
}

/// The global shortcuts, by name: `open` (checks a text not checked yet; else the issue at the caret, or the next one), `next`, `prev`, `primary` (apply the
/// fix; with a hint first, show the answer, and apply it when pressed again), `ignore`.
pub fn shortcut(app: &AppHandle, state: &Shared, name: &str) -> Result<(), String> {
    let current = {
        let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let card = s.card.as_ref().filter(|k| k.mode == CardMode::Issue).and_then(|k| k.issue);
        card.and_then(|n| s.current.as_ref().and_then(|c| c.field.issues().get(n).map(|i| (n, i.action))))
    };
    match (name, current) {
        // A text not checked yet (only ⌃⌥I checks, or it was too short to check by itself): checked now.
        ("open", None) if engine::ask(state) => {}
        ("open", None) | ("next", None) | ("prev", None) => engine::nav(state, 0),
        ("open", Some(_)) | ("next", Some(_)) => engine::nav(state, 1),
        ("prev", Some(_)) => engine::nav(state, -1),
        ("primary", Some((n, inmargin_core::Action::None))) if config::load().mode == "hint" => return act(app, state, n, "reveal"),
        ("primary", Some((n, inmargin_core::Action::Accepted))) => return act(app, state, n, "undo"),
        ("primary", Some((n, _))) => return act(app, state, n, "accept"),
        ("ignore", Some((n, _))) => return act(app, state, n, "dismiss"),
        ("primary", None) | ("ignore", None) => return Err("no issue open: ⌃⌥I opens one".into()),
        _ => return Err(format!("unknown shortcut {name}")),
    }
    Ok(())
}

/// Applies every open fix, last first so the earlier ones keep their place in the text.
pub fn fix_all(app: &AppHandle, state: &Shared) -> Result<usize, String> {
    let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let c = s.current.as_ref().ok_or("no field")?;
    let edits = c.field.open_issues().filter_map(|(n, _)| c.field.fix_of(n)).collect();
    drop(s);
    write_fixes(app, state, edits)
}

/// Writes fixes into the current field. Each counts as applied only once the field took it; when it didn't take them all,
/// the panel opens with what is left and says so.
fn write_fixes(app: &AppHandle, state: &Shared, mut edits: Vec<ax::Edit>) -> Result<usize, String> {
    // Last first: an earlier issue keeps its place when a later one is applied.
    edits.sort_by_key(|(start, ..)| std::cmp::Reverse(*start));
    let (el, pid, id) = {
        let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        one_at_a_time(&s)?;
        let at = s.current.as_ref().map(|c| (c.el.clone(), c.focus.pid, c.focus.id)).ok_or("no field")?;
        s.card = None;
        s.applying = true;
        at
    };
    refocus(pid);
    let results = ax::apply(&el, &edits);
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.applying = false;
    let failed = results.iter().find_map(|r| r.as_ref().err()).cloned();
    let done = results.iter().filter(|r| r.is_ok()).count();
    if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
        for ((start, end, _, fix), _) in edits.iter().zip(&results).filter(|(_, r)| r.is_ok()) {
            if let Some(n) = c.field.at(*start, *end, fix) {
                c.field.accept(n);
            }
        }
    }
    if failed.is_some() {
        refused(&mut s, id);
    }
    drop(s);
    engine::paint(app, state);
    match failed {
        Some(e) => {
            eprintln!("fix: {} took {done} of {} ({e})", ax::bundle_of(pid), edits.len());
            Err(format!("{} didn't take every change ({e})", ax::bundle_of(pid)))
        }
        None => Ok(done),
    }
}

/// Two writes at once (a double click) would write twice, or into each other.
fn one_at_a_time(s: &engine::State) -> Result<(), String> {
    if s.applying { Err("still writing the last one".into()) } else { Ok(()) }
}

/// Says, in the panel, that the app didn't take a change.
fn refused(s: &mut engine::State, id: u64) {
    if let Some(frame) = s.current.as_ref().filter(|c| c.focus.id == id).and_then(|c| c.focus.frame) {
        s.card = Some(Card { refused: true, ..Card::panel(frame) });
    }
}

#[tauri::command]
async fn apply_all(app: AppHandle, state: State<'_, Shared>) -> Result<usize, String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || fix_all(&app, &st)).await.map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
pub struct Version {
    /// What it was written for (`engine::target`): the page shows it, and `use_version` writes it, only while that holds.
    target: String,
    text: String,
}

/// Another version of the field's text in a tone (formal, concise, casual…), asked of the server when wanted.
#[tauri::command]
async fn version(state: State<'_, Shared>, tone: String) -> Result<Version, String> {
    ask_version(state.inner(), &tone).await
}

pub async fn ask_version(state: &Shared, tone: &str) -> Result<Version, String> {
    let (text, origin, target) = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref()
        .map(|c| (c.field.text().to_string(), c.origin.clone(), engine::target(c))).ok_or("no field")?;
    let text = api::rewrite(&origin, &text, tone).await.map_err(|e| e.to_string())?;
    Ok(Version { target, text })
}

/// Puts a version in place of the whole text, if it was written for this sign-in, this field and this text
/// (`target`): never into another field, nor over words changed since it was asked for.
pub fn use_text(app: &AppHandle, state: &Shared, text: &str, target: &str) -> Result<(), String> {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let c = s.current.as_ref().ok_or("no field")?;
    if engine::target(c) != target {
        return Err("the text changed since this version was written".into());
    }
    one_at_a_time(&s)?;
    let (el, pid, id, base) = (c.el.clone(), c.focus.pid, c.focus.id, c.field.text().to_string());
    s.card = None;
    s.applying = true;
    drop(s);
    refocus(pid);
    // Over the text it was written for: refused if the field holds anything else now.
    let done = el.replace_all(&base, text);
    // As the field has it (a rich editor keeps invisible characters the version doesn't have).
    let written = el.text().unwrap_or_else(|| text.to_string());
    {
        let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        s.applying = false;
        if done.is_ok() {
            if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
                c.field.adopt(&written, std::time::Instant::now());
            }
        } else {
            refused(&mut s, id);
        }
    }
    done.map_err(|e| format!("the app didn't take the change ({e})"))?;
    engine::paint(app, state);
    Ok(())
}

#[tauri::command]
async fn use_version(app: AppHandle, state: State<'_, Shared>, text: String, target: String) -> Result<(), String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || use_text(&app, &st, &text, &target)).await.map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
pub struct Draft {
    /// What it was written for, as a version's.
    target: String,
    #[serde(flatten)]
    replies: api::Replies,
}

/// Answers to the conversation above the field: three to choose from, or the one the writer asked for (`intent`, or what
/// the field already says). Only where the person switched it on; nothing is written until they choose.
pub async fn draft(state: &Shared, intent: Option<String>) -> Result<Draft, String> {
    let (el, origin, target, bundle, said) = {
        let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let c = s.current.as_ref().filter(|c| engine::can_reply(&s, c)).ok_or("not switched on here")?;
        let said = intent.or_else(|| Some(c.field.text().trim().to_string()).filter(|t| !t.is_empty()));
        (c.el.clone(), c.origin.clone(), engine::target(c), c.focus.bundle.clone(), said)
    };
    let talk = tauri::async_runtime::spawn_blocking(move || el.conversation()).await.map_err(|e| e.to_string())?.ok_or("no conversation")?;
    let replies = api::reply(&origin, &talk, said.as_deref(), &bundle).await.map_err(|e| e.to_string())?;
    Ok(Draft { target, replies })
}

#[tauri::command]
async fn draft_reply(state: State<'_, Shared>, intent: Option<String>) -> Result<Draft, String> {
    draft(state.inner(), intent).await
}

/// From the panel to the answers.
#[tauri::command]
fn open_reply(state: State<Shared>) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(frame) = s.current.as_ref().and_then(|c| c.focus.frame) {
        s.card = Some(Card::reply(frame));
    }
}

/// How wide the corner's button is, once its page drew it.
#[tauri::command]
fn pill_width(state: State<Shared>, w: f64) {
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pill = Some(w.clamp(40.0, 320.0));
}

/// The mistakes that repeat most, for the window's first page. None when signed out.
#[tauri::command]
async fn patterns() -> Result<Vec<api::Pattern>, String> {
    let Some(origin) = config::load().origin() else { return Ok(Vec::new()) };
    api::patterns(&origin).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn page_error(state: State<Shared>, page: String, msg: String) {
    eprintln!("page {page}: {msg}");
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.page_errors.push(format!("{page}: {msg}"));
    let n = s.page_errors.len();
    if n > 20 {
        s.page_errors.drain(..n - 20);
    }
}

#[tauri::command]
fn card_nav(state: State<Shared>, dir: i32) {
    engine::nav(&state, dir);
    let st = state.inner().clone();
    std::thread::spawn(move || refocus_current(&st));
}

/// The app joins the never-read list: "Pause in this app" (the panel gives way to how to undo it), or the settings.
#[tauri::command]
fn exclude_app(state: State<Shared>, bundle: String, name: String) -> Result<(), String> {
    config::update(|c| c.exclude(&bundle, &name)).map_err(|e| e.to_string())?;
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let pid = s.current.as_ref().filter(|c| c.focus.bundle == bundle).map(|c| c.focus.pid);
    if let (Some(card), Some(pid)) = (s.card.take(), pid) {
        s.notice = Some(engine::Notice::paused(&bundle, &name, None, pid, card.anchor));
    }
    Ok(())
}

/// The site joins the never-read list, in every browser: "Pause on this site" in a browser's panel, or the settings
/// (what was typed there: "docs.google.com", or an address). Says which site it took.
#[tauri::command]
fn exclude_site(state: State<Shared>, site: String) -> Result<String, String> {
    let mut taken = None;
    config::update(|c| taken = c.exclude_site(&site)).map_err(|e| e.to_string())?;
    let taken = taken.ok_or_else(|| format!("\"{}\" isn't a site. Type one like docs.google.com.", site.trim()))?;
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let on = s.current.as_ref().filter(|c| c.site.as_deref() == Some(taken.as_str())).map(|c| (c.focus.bundle.clone(), c.focus.pid));
    if let (Some(card), Some((bundle, pid))) = (s.card.as_ref().map(|c| c.anchor), on) {
        s.card = None;
        s.notice = Some(engine::Notice::paused(&bundle, &ax::name_of(pid), Some(&taken), pid, card));
    }
    Ok(taken)
}

/// Reads on that site again.
#[tauri::command]
fn include_site(state: State<Shared>, site: String) -> Result<(), String> {
    config::update(|c| c.include_site(&site)).map_err(|e| e.to_string())?;
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).notice = None;
    Ok(())
}

/// Reads in that app again.
#[tauri::command]
fn include_app(state: State<Shared>, bundle: String) -> Result<(), String> {
    config::update(|c| c.include(&bundle)).map_err(|e| e.to_string())?;
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).notice = None;
    Ok(())
}

#[derive(Serialize)]
struct AppRow {
    id: String,
    name: String,
    icon: Option<String>,
}

/// Where people talk: offered first, when they are on this computer.
const TALK: [&str; 12] = [
    "com.tinyspeck.slackmacgap", "com.apple.mail", "net.whatsapp.WhatsApp", "com.apple.MobileSMS", "com.microsoft.teams2", "com.microsoft.Outlook",
    "com.hnc.Discord", "ru.keepcoder.Telegram", "com.tdesktop.Telegram", "com.readdle.SparkDesktop", "com.superhuman.electron", "org.whispersystems.signal-desktop",
];

/// The apps whose conversation may be read, and the ones it could be: chat and mail apps on this computer.
#[tauri::command]
async fn context_apps() -> Result<Vec<AppRow>, String> {
    let list = || {
        let c = config::load();
        let mut ids: Vec<String> = c.context_apps.keys().cloned().collect();
        ids.extend(TALK.iter().map(|id| id.to_string()).filter(|id| !c.context_apps.contains_key(id)));
        ids.retain(|id| !c.excluded.contains(id));
        let found = ax::find_apps(&ids);
        ids.into_iter().zip(found).filter_map(|(id, a)| a.map(AppRow::from).or_else(|| c.context_apps.get(&id).map(|name| AppRow { name: name.clone(), id, icon: None }))).collect()
    };
    tauri::async_runtime::spawn_blocking(list).await.map_err(|e| e.to_string())
}

/// Lets the conversation above a field of this app be read, or not any more.
#[tauri::command]
fn context_app(bundle: String, name: String, on: bool) -> Result<(), String> {
    config::update(|c| {
        if on { c.context_apps.insert(bundle, name); } else { c.context_apps.remove(&bundle); }
    })
    .map_err(|e| e.to_string())
}

impl From<ax::App> for AppRow {
    fn from(a: ax::App) -> AppRow {
        use base64::Engine;
        let url = |png| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
        AppRow { id: a.id, name: a.name, icon: a.icon.map(url) }
    }
}

/// The never-read list, as this system's apps (the other's are kept, and can't be open here).
#[tauri::command]
async fn excluded_apps() -> Result<Vec<AppRow>, String> {
    let list = || {
        let c = config::load();
        let ids: Vec<String> = c.excluded.iter().filter(|id| id.ends_with(".exe") == cfg!(windows)).cloned().collect();
        let found = ax::find_apps(&ids);
        ids.into_iter().zip(found).map(|(id, a)| a.map(AppRow::from).unwrap_or_else(|| AppRow { name: c.excluded_name(&id), id, icon: None })).collect()
    };
    tauri::async_runtime::spawn_blocking(list).await.map_err(|e| e.to_string())
}

/// An app's icon, to show it by.
#[tauri::command]
async fn app_icon(bundle: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || ax::find_apps(&[bundle]).pop().flatten().and_then(|a| AppRow::from(a).icon)).await.ok().flatten()
}

/// The apps that could join it.
#[tauri::command]
async fn other_apps() -> Result<Vec<AppRow>, String> {
    let list = || {
        let (c, own) = (config::load(), ax::bundle_of(std::process::id() as i32));
        ax::apps().into_iter().filter(|a| a.id != own && !c.excluded.contains(&a.id)).map(AppRow::from).collect()
    };
    tauri::async_runtime::spawn_blocking(list).await.map_err(|e| e.to_string())
}

/// Async: on Windows a synchronous command runs on the main thread, and making a window from there never returns
/// (the panel's Settings froze the app).
#[tauri::command]
async fn open_settings(app: AppHandle, state: State<'_, Shared>, page: Option<String>) -> Result<(), String> {
    clear_card(&state);
    tray::hide(&app);
    show_page(&app, page.as_deref());
    Ok(())
}

fn anyhow_issue(len: usize, n: usize) -> Result<(), String> {
    if n < len { Ok(()) } else { Err(format!("no issue {n}")) }
}

/// The app being written in, given the keyboard back if a click on our windows took it.
fn refocus_current(state: &Shared) {
    let pid = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().map(|c| c.focus.pid);
    if let Some(pid) = pid {
        refocus(pid);
    }
}

/// A click on our card may have brought this app to the front: give the keyboard back to the app being written in.
fn refocus(pid: i32) {
    if ax::frontmost_pid() == Some(std::process::id() as i32) {
        ax::activate(pid);
        std::thread::sleep(Duration::from_millis(180));
    }
}

#[tauri::command]
async fn card_action(app: AppHandle, state: State<'_, Shared>, start: usize, end: usize, fix: String, action: String) -> Result<(), String> {
    // By its words, not its number: the list may have changed since the page drew it.
    let n = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).current.as_ref().and_then(|c| c.field.at(start, end, &fix)).ok_or("that issue is gone")?;
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || act(&app, &st, n, &action)).await.map_err(|e| e.to_string())?
}

pub fn use_rewrite(app: &AppHandle, state: &Shared) -> Result<(), String> {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let c = s.current.as_ref().ok_or("no field")?;
    one_at_a_time(&s)?;
    let text = c.field.rewrite.clone().ok_or("no rewrite")?;
    let (el, pid, base) = (c.el.clone(), c.focus.pid, c.field.text().to_string());
    s.card = None;
    s.applying = true;
    drop(s);
    refocus(pid);
    let done = el.replace_all(&base, &text);
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).applying = false;
    done.map_err(|e| format!("the app didn't take the change ({e})"))?;
    engine::paint(app, state);
    Ok(())
}

#[tauri::command]
async fn apply_rewrite(app: AppHandle, state: State<'_, Shared>) -> Result<(), String> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || use_rewrite(&app, &st)).await.map_err(|e| e.to_string())?
}

pub fn toggle_panel(state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if s.card.as_ref().is_some_and(|c| c.mode != CardMode::Issue) {
        s.card = None;
    } else if let Some((frame, empty)) = s.current.as_ref().and_then(|c| Some((c.focus.frame?, c.field.text().trim().is_empty() && engine::can_reply(&s, c)))) {
        s.card = Some(if empty { Card::reply(frame) } else { Card::panel(frame) });
    }
}

#[tauri::command]
fn badge_click(state: State<Shared>) {
    toggle_panel(&state);
    let st = state.inner().clone();
    std::thread::spawn(move || refocus_current(&st));
}

fn clear_card(state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    (s.card, s.notice) = (None, None);
}

#[tauri::command]
fn close_card(state: State<Shared>) {
    clear_card(&state);
    let st = state.inner().clone();
    std::thread::spawn(move || refocus_current(&st));
}

#[tauri::command]
fn card_height(app: AppHandle, state: State<Shared>, h: f64) {
    engine::card_height(&app, &state, h.clamp(40.0, 620.0));
}

#[tauri::command]
fn open_portal(app: AppHandle) {
    tray::hide(&app);
    open_web(&app);
}

#[tauri::command]
fn open_dictionary(app: AppHandle) {
    let _ = app.opener().open_url(format!("{}/dictionary", config::load().web_url()), None::<&str>);
}

/// The web app, in the browser: what was sent, the mistakes that come back, agents.
pub fn open_web(app: &AppHandle) {
    let _ = app.opener().open_url(config::load().web_url(), None::<&str>);
}

fn floating(app: &AppHandle, label: &str, page: &str, w: f64, h: f64) -> tauri::Result<tauri::WebviewWindow> {
    frameless(app, label, page, w, h).focusable(false).build()
}

fn frameless<'a>(app: &'a AppHandle, label: &str, page: &str, w: f64, h: f64) -> tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    tauri::WebviewWindowBuilder::new(app, label, tauri::WebviewUrl::App(page.into()))
        .title(config::NAME)
        .inner_size(w, h)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .focused(false)
        // A click on a window that isn't key is otherwise only "activate": the card's buttons would need two.
        .accept_first_mouse(true)
        .visible(false)
}

/// The card that offers a newer version, at the corner where the system shows its notifications (top right on a Mac,
/// bottom right on Windows). Like the hint card, it never takes the keyboard.
pub fn show_update_card(app: &AppHandle) {
    const W: f64 = 340.0;
    const H: f64 = 66.0;
    const GAP: f64 = 12.0;
    if app.get_webview_window("update").is_some() {
        return;
    }
    let Ok(w) = floating(app, "update", "update.html", W, H) else { return };
    #[cfg(target_os = "macos")]
    popover(&w);
    engine::non_activating(&w);
    if let Ok(Some(m)) = app.primary_monitor() {
        let (sf, area) = (m.scale_factor(), m.work_area());
        let (pos, size) = (area.position.to_logical::<f64>(sf), area.size.to_logical::<f64>(sf));
        let y = if cfg!(windows) { pos.y + size.height - H - GAP } else { pos.y + GAP };
        engine::place(&w, ax::Rect { x: pos.x + size.width - W - GAP, y, w: W, h: H });
    }
    engine::reveal(&w);
}

/// "Not now": the card asks again tomorrow; the menu and Settings still have it.
#[tauri::command]
fn later_update(app: AppHandle) {
    update::later();
    if let Some(w) = app.get_webview_window("update") {
        let _ = w.close();
    }
}

/// The system's shadow, around what the page paints: its corners are the page's.
#[cfg(target_os = "macos")]
fn popover(w: &tauri::WebviewWindow) {
    let _ = w.set_shadow(true);
}

/// The first run's welcome: what InMargin does, sign in, Accessibility, languages, the web app.
pub fn show_welcome(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("welcome") {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = tauri::WebviewWindowBuilder::new(app, "welcome", tauri::WebviewUrl::App("welcome.html".into()))
        .title(config::NAME)
        .inner_size(600.0, 640.0)
        .resizable(false)
        .center()
        .build();
}

#[tauri::command]
fn finish_welcome(app: AppHandle) -> Result<(), String> {
    config::update(|c| c.onboarded = true).map_err(|e| e.to_string())?;
    if let Some(w) = app.get_webview_window("welcome") {
        let _ = w.close();
    }
    Ok(())
}

pub fn show_settings(app: &AppHandle) {
    show_page(app, None);
}

/// The window, on one of its pages (a section of index.html); where it was, without one.
pub fn show_page(app: &AppHandle, page: Option<&str>) {
    if let Some(w) = app.get_webview_window("settings") {
        if let Some(p) = page {
            let _ = w.emit("go", p);
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let url = format!("index.html#{}", page.unwrap_or("home"));
    let b = tauri::WebviewWindowBuilder::new(app, "settings", tauri::WebviewUrl::App(url.into())).title(config::NAME).inner_size(860.0, 660.0).min_inner_size(640.0, 480.0);
    // The page goes up to the top, under the window's buttons.
    #[cfg(target_os = "macos")]
    let b = b.title_bar_style(tauri::TitleBarStyle::Overlay).hidden_title(true).traffic_light_position(tauri::LogicalPosition::new(18.0, 22.0));
    if let Err(e) = b.build() {
        eprintln!("settings: {e}");
    }
}

/// Every panic, with where it happened and a backtrace, appended to panic.log in the app's folder (the app keeps
/// going: the engine restarts its loop). A release build has no console to show it otherwise.
fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let trace = std::backtrace::Backtrace::force_capture();
        let line = format!("{} {} [{thread}] {info}\n{trace}\n\n", chrono::Utc::now().to_rfc3339(), env!("CARGO_PKG_VERSION"));
        let _ = std::fs::create_dir_all(config::dir());
        let path = config::dir().join("panic.log");
        // Keep it small: start over past 1 MB.
        if std::fs::metadata(&path).map(|m| m.len() > 1 << 20).unwrap_or(false) {
            let _ = std::fs::remove_file(&path);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(line.as_bytes());
        }
        default(info);
    }));
}

pub fn run() {
    log_panics();
    let state: Shared = Default::default();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, None))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, event| {
                    use tauri_plugin_global_shortcut::ShortcutState;
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let Some(name) = SHORTCUTS.iter().find(|(_, code)| sc.key == *code).map(|(n, _)| *n) else { return };
                    let (app, state) = (app.clone(), app.state::<Shared>().inner().clone());
                    std::thread::spawn(move || {
                        if let Err(e) = shortcut(&app, &state, name) {
                            eprintln!("shortcut {name}: {e}");
                        }
                    });
                })
                .build(),
        )
        .manage(state.clone())
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let h = app.handle().clone();
            let overlay = floating(&h, "overlay", "overlay.html", 400.0, 100.0)?;
            overlay.set_ignore_cursor_events(true)?;
            let card = floating(&h, "card", "card.html", 340.0, 160.0)?;
            #[cfg(target_os = "macos")]
            popover(&card);
            let badge = floating(&h, "badge", "badge.html", 34.0, 22.0)?;
            engine::non_activating(&badge);
            engine::non_activating(&card);
            tray::build(&h)?;

            i18n::pick(&config::load().ui_language);
            let account = MenuItem::with_id(app, "account", i18n::t("m_not_signed"), false, None::<&str>)?;
            let _ = ACCOUNT_ITEM.set(account.clone());
            let web = MenuItem::with_id(app, "web", i18n::t("m_web"), true, None::<&str>)?;
            let open = MenuItem::with_id(app, "open", i18n::t("m_open"), true, None::<&str>)?;
            let welcome = MenuItem::with_id(app, "welcome", i18n::t("m_welcome"), true, None::<&str>)?;
            let upd = MenuItem::with_id(app, "update", i18n::t("m_update"), !config::DEV, None::<&str>)?;
            let _ = UPDATE_ITEM.set(upd.clone());
            let pause = MenuItem::with_id(app, "pause", i18n::t("m_pause"), true, None::<&str>)?;
            let _ = PAUSE_ITEM.set(pause.clone());
            let quit = MenuItem::with_id(app, "quit", i18n::t("m_quit"), true, None::<&str>)?;
            let _ = WORDS.set([(open.clone(), "m_open"), (web.clone(), "m_web"), (welcome.clone(), "m_welcome"), (quit.clone(), "m_quit")]);
            let menu = Menu::with_items(app, &[&account, &PredefinedMenuItem::separator(app)?, &open, &web, &welcome, &upd, &pause, &PredefinedMenuItem::separator(app)?, &quit])?;
            #[allow(deprecated)]
            TrayIconBuilder::with_id("main")
                .icon(Image::from_bytes(TRAY)?)
                .icon_as_template(true)
                .tooltip(config::NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|t, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = ev {
                        let app = t.app_handle();
                        tray::icon_is_at(app, rect);
                        let c = config::load();
                        // Before it is set up, the panel would have nothing to say.
                        if !c.onboarded {
                            show_welcome(app);
                        } else if !ax::is_trusted() || c.origin().is_none() {
                            show_page(app, Some("home"));
                        } else {
                            tray::toggle(app);
                        }
                    }
                })
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "open" => show_settings(app),
                    "web" => open_web(app),
                    "welcome" => show_welcome(app),
                    "update" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let result = if update::available().is_some() { update::install(app.clone()).await } else { update::check(&app).await.map(|_| ()) };
                            if let Err(e) = result {
                                eprintln!("update: {e}");
                                show_update(&app, update::available().as_deref());
                            }
                        });
                    }
                    "pause" => {
                        let paused = !config::load().paused;
                        let _ = save(Settings { paused: Some(paused), ..Default::default() });
                        show_paused(app, paused);
                        let _ = app.emit("settings", ());
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            // Next to the release's, the same icon: a dev build says so beside it.
            if config::DEV && let Some(t) = app.tray_by_id("main") {
                let _ = t.set_title(Some("DEV"));
            }

            {
                use tauri_plugin_global_shortcut::{GlobalShortcutExt, Modifiers, Shortcut};
                for (name, code) in SHORTCUTS {
                    if let Err(e) = app.global_shortcut().register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), code)) {
                        eprintln!("shortcut {name}: {e}");
                    }
                }
            }
            let trusted = ax::is_trusted();
            let c = config::update(|c| {
                if !c.onboarded && c.refresh_token.is_some() && trusted {
                    // Set up before the welcome existed: nothing to show.
                    c.onboarded = true;
                }
                c.adopt();   // its account is asked below
                c.clone()
            })
            .unwrap_or_else(|_| config::load());
            if let Err(e) = open_at_login(&h, c.launch_at_login) {
                eprintln!("{e}");
            }
            if c.refresh_token.is_some() && c.account.is_none() {
                tauri::async_runtime::spawn(async { let _ = oauth::learn_account().await; });
            }
            if !c.onboarded {
                show_welcome(&h);
            } else if !ax::is_trusted() || c.api_url.is_empty() || c.refresh_token.is_none() {
                show_settings(&h);
            }
            engine::spawn(h.clone(), state.clone());
            update::spawn(h.clone());
            if config::DEV || std::env::var("INMARGIN_DEBUG").is_ok() {
                debug::spawn(h, state.clone());
            }
            Ok(())
        })
        .on_window_event(|w, ev| {
            match ev {
                // They clicked elsewhere.
                tauri::WindowEvent::Focused(false) if w.label() == "tray" => tray::hide(w.app_handle()),
                // Alt+F4: the panel is made once.
                tauri::WindowEvent::CloseRequested { api, .. } if w.label() == "tray" => {
                    api.prevent_close();
                    tray::hide(w.app_handle());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state, save_settings, sign_in, sign_out, request_permission, card_action, apply_rewrite, badge_click, close_card,
            card_height, open_portal, open_dictionary, card_nav, exclude_app, include_app, exclude_site, include_site, excluded_apps, other_apps, open_settings, apply_all, version, use_version, page_error, finish_welcome, install_update, check_update, later_update,
            draft_reply, open_reply, pill_width, patterns, context_apps, context_app, app_icon, tray::tray_height, tray::close_tray
        ])
        .run(tauri::generate_context!())
        .expect("error while running InMargin");
}
