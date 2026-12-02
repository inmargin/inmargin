// The loop that follows the focused text field of the app in front, ten times a second: reads its text, keeps the
// field's issues on their words (inmargin_core::Field), asks the server for a check after a pause in typing, finds
// where each issue is on screen, and tells the windows what to draw. A field that empties after holding text was
// sent: it goes to the memory.
use crate::{api, config};
use inmargin_ax::{self as ax, Element, Focus, Rect};
use inmargin_core::{Field, Issue, Status};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const DEBOUNCE: Duration = Duration::from_millis(900);
/// How long a check's answer is reused for the same text.
const CACHE_FOR: Duration = Duration::from_secs(30 * 60);
const TICK: Duration = Duration::from_millis(100);
/// How long the card stays after the mouse leaves its issue (time to reach the card).
const CARD_GRACE: Duration = Duration::from_millis(450);

pub const CARD_W: f64 = 320.0;

pub struct Current {
    /// The text's language, detected on the device ("en", "pt"…); None while too short to tell.
    pub language: Option<String>,
    pub focus: Focus,
    pub el: Element,
    pub field: Field,
    /// Where each open issue is on screen: (issue index, one rect per line).
    pub rects: Vec<(usize, Vec<Rect>)>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardMode {
    Issue,
    Panel,
}

#[derive(Clone, Debug, Serialize)]
pub struct Card {
    pub mode: CardMode,
    pub issue: Option<usize>,
    /// What it points at: the issue's first line, or the field (the panel).
    pub anchor: Rect,
    /// Where it is: under the anchor, or above when it wouldn't fit below; inside the anchor's screen.
    pub rect: Rect,
    #[serde(skip)]
    pub left_at: Option<Instant>,
    /// Opened by a click, a shortcut or the test door: stays without the mouse, until typing, a click elsewhere or ×.
    pub pinned: bool,
}

impl Card {
    pub fn issue(n: usize, anchor: Rect, pinned: bool) -> Card {
        Card { mode: CardMode::Issue, issue: Some(n), anchor, rect: fit(CardMode::Issue, anchor, 140.0), left_at: None, pinned }
    }
    pub fn panel(field: Rect) -> Card {
        Card { mode: CardMode::Panel, issue: None, anchor: field, rect: fit(CardMode::Panel, field, 320.0), left_at: None, pinned: true }
    }
}

/// Where a card of height `h` goes: an issue's card under its words (left edges near), the panel under the field
/// (right edges on the badge's). Flipped above when the screen ends first, and kept inside the screen sideways.
pub fn fit(mode: CardMode, anchor: Rect, h: f64) -> Rect {
    let (mut x, below) = match mode {
        CardMode::Issue => (anchor.x - 18.0, anchor.y + anchor.h + 6.0),
        CardMode::Panel => (anchor.x + anchor.w - CARD_W, anchor.y + anchor.h + 6.0),
    };
    let screens = ax::screens();
    let (cx, cy) = (anchor.x + anchor.w.min(40.0) / 2.0, anchor.y + anchor.h / 2.0);
    // The screen it is on, or the nearest one (a window can hang off every screen).
    let dist = |r: &Rect| {
        let dx = (r.x - cx).max(0.0).max(cx - (r.x + r.w));
        let dy = (r.y - cy).max(0.0).max(cy - (r.y + r.h));
        dx * dx + dy * dy
    };
    let Some(scr) = screens.iter().copied().min_by(|a, b| dist(a).total_cmp(&dist(b))) else {
        return Rect { x, y: below, w: CARD_W, h };
    };
    // The Dock and the menu bar take some of it: room for both. Below when it fits, else above; when neither fits,
    // the side with more room, the card shortened to it (its page scrolls).
    let (top, bottom) = (scr.y + 28.0, scr.y + scr.h - 12.0);
    let above_end = anchor.y - 6.0;
    let (room_below, room_above) = (bottom - below, above_end - top);
    let (y, h) = if h <= room_below {
        (below, h)
    } else if h <= room_above {
        (above_end - h, h)
    } else if room_below >= room_above {
        (below, room_below.max(60.0))
    } else {
        (top, room_above.max(60.0))
    };
    x = x.clamp(scr.x + 4.0, (scr.x + scr.w - CARD_W - 4.0).max(scr.x + 4.0));
    Rect { x, y, w: CARD_W, h }
}

#[derive(Default)]
pub struct State {
    pub current: Option<Current>,
    pub card: Option<Card>,
    pub trusted: bool,
    pub signed_in: bool,
    pub paused: bool,
    pub last_error: Option<String>,
    pub last_check: Option<(String, u64)>,
    pub sent: usize,
    /// A fix is being written into the field: its text is half-changed until then, don't read it.
    pub applying: bool,
    /// The left mouse button, last tick: a press is a click.
    mouse_was_down: bool,
    /// Checks of texts seen lately (by text): coming back to a field, or to the same words, needs no new check.
    cache: std::collections::HashMap<String, (Instant, Vec<inmargin_core::Issue>, Option<String>)>,
    /// What was sent lately (a hash of the text, when): the same text again is not remembered twice.
    recent: Vec<(u64, Instant)>,
    /// The pages' last JavaScript errors.
    pub page_errors: Vec<String>,
    /// Where the badge is (a click there is the badge's, not "elsewhere").
    pub badge_rect: Option<Rect>,
    /// Why nothing is shown, for the settings window and tests.
    pub idle_reason: String,
    /// What was last painted, to emit only changes.
    painted: String,
    carded: String,
}

pub type Shared = Arc<Mutex<State>>;

/// Everything the windows draw, in screen points.
#[derive(Serialize, Clone)]
pub struct Paint {
    pub visible: bool,
    pub frame: Rect,
    pub status: Status,
    pub open: usize,
    /// Only suggestions are open: nothing is wrong.
    pub soft: bool,
    pub marks: Vec<Mark>,
    pub rewrite: bool,
}

#[derive(Serialize, Clone)]
pub struct Mark {
    pub n: usize,
    pub severity: String,
    pub category: String,
    pub rects: Vec<Rect>,
    pub hovered: bool,
}

#[derive(Serialize, Clone)]
pub struct CardView {
    pub mode: CardMode,
    pub issue: Option<(usize, Issue)>,
    /// Which of the open issues it is, 1-based, and how many there are.
    pub position: (usize, usize),
    pub issues: Vec<(usize, Issue)>,
    pub rewrite: Option<String>,
    pub status: Status,
    pub app: String,
    pub app_name: String,
    pub pinned: bool,
    /// The field's text (the panel builds versions of it).
    pub text: String,
}

fn visible_issues(f: &Field) -> Vec<(usize, Issue)> {
    f.open_issues().map(|(n, i)| (n, i.clone())).collect()
}

/// Sending, watched by its own thread (a tap or a click lasts less than the engine's tick): a Return press, or a click on
/// a button (a Send button). When the last one was, and whether a Return was ever seen (macOS may not let an app see
/// keys: then emptied fields count as sent, as before).
static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static LAST_RETURN_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RETURN_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// `persist`: a real key press (the watcher) proves this Mac shows keys; a test's simulated one proves nothing.
pub fn mark_return(persist: bool) {
    use std::sync::atomic::Ordering;
    let ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    LAST_RETURN_MS.store(ms.max(1), Ordering::Relaxed);
    if !RETURN_SEEN.swap(true, Ordering::Relaxed) && persist {
        // Remembered across restarts: a clear right after launch isn't taken for a send.
        let mut c = config::load();
        if !c.sees_return {
            c.sees_return = true;
            let _ = config::save(&c);
        }
    }
}

fn watch_return() {
    START.get_or_init(Instant::now);
    if config::load().sees_return {
        RETURN_SEEN.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    std::thread::spawn(|| {
        let (mut was, mut clicked) = (false, false);
        loop {
            let down = ax::key_down(36) || ax::key_down(76);   // Return, keypad Enter
            if down && !was {
                mark_return(true);
            }
            was = down;
            // A click on a button counts like a Return (it doesn't prove this Mac shows keys).
            let click = ax::mouse_down();
            if click && !clicked {
                let (x, y) = ax::mouse();
                if ax::button_at(x, y) {
                    mark_return(false);
                }
            }
            clicked = click;
            std::thread::sleep(Duration::from_millis(8));
        }
    });
}

/// A field that emptied was sent when Return was pressed, or a button clicked, just before; without either, it was cleared (select all and
/// delete, cut, a draft thrown away): not something to remember.
fn was_sent() -> bool {
    !RETURN_SEEN.load(std::sync::atomic::Ordering::Relaxed) || return_just_pressed()
}

/// Return (or a click on a button) in the last moment.
fn return_just_pressed() -> bool {
    use std::sync::atomic::Ordering;
    let now = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let at = LAST_RETURN_MS.load(Ordering::Relaxed);
    at > 0 && now.saturating_sub(at) < 1500
}

/// One-line text fields (the Accessibility roles; Windows' are named the same in ax).
const TEXT_FIELDS: [&str; 2] = ["AXTextField", "AXComboBox"];

/// Whether a sent text belongs in the memory: written in a message box, a few words at least, and not the same text as
/// one sent lately. A message box: several lines, or a one-line box that emptied right after Return or a click on a
/// button (WhatsApp's and many chat apps' composers are one-line fields). A search box or an address bar keeps its text
/// after Return.
fn worth_remembering(s: &mut State, sent: &inmargin_core::Sent, role: &str, now: Instant) -> bool {
    use std::hash::{Hash, Hasher};
    let message_box = role == "AXTextArea" || (TEXT_FIELDS.contains(&role) && return_just_pressed());
    if !was_sent() || !message_box || inmargin_core::text::words(&sent.text) < 3 {
        return false;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sent.text.trim().hash(&mut h);
    let h = h.finish();
    s.recent.retain(|(_, at)| now.duration_since(*at) < Duration::from_secs(12 * 3600));
    if s.recent.iter().any(|(x, _)| *x == h) {
        return false;
    }
    s.recent.push((h, now));
    true
}

/// The language a text is in, when there are a few words to go on ("en", "pt"…): any language is checked.
fn language_of(text: &str) -> Option<String> {
    (inmargin_core::text::words(text) >= 4).then(|| ax::language(text)).flatten().map(|l| l.split(['-', '_']).next().unwrap_or("").to_string())
}

/// Words the macOS spell checker doesn't know, as issues: typos a language model can let through. Names (capitalized),
/// code, links and handles are left alone. Asked on the main thread (AppKit).
fn spelling(app: &AppHandle, text: &str, lang: &str) -> Vec<inmargin_core::Issue> {
    let (tx, rx) = std::sync::mpsc::channel();
    let (t, l) = (text.to_string(), lang.to_string());
    if app.run_on_main_thread(move || { let _ = tx.send(ax::misspellings(&t, &l)); }).is_err() {
        return Vec::new();
    }
    let Ok(found) = rx.recv_timeout(Duration::from_secs(2)) else { return Vec::new() };
    let units: Vec<u16> = text.encode_utf16().collect();
    let around = |i: usize| -> String {
        // The token the word sits in, to skip `code`, links, @handles, paths.
        let (mut a, mut b) = (i, i);
        while a > 0 && units[a - 1] != 0x20 && units[a - 1] != 0x0a { a -= 1; }
        while b < units.len() && units[b] != 0x20 && units[b] != 0x0a { b += 1; }
        String::from_utf16_lossy(&units[a..b])
    };
    found
        .into_iter()
        .filter(|m| {
            let token = around(m.start);
            !m.word.chars().next().is_some_and(char::is_uppercase)
                && !m.word.chars().any(|c| c.is_ascii_digit() || c == '_')
                && !["`", "@", "/", "://", "#"].iter().any(|x| token.contains(x))
        })
        .map(|m| inmargin_core::Issue {
            start: m.start, end: m.end, original: m.word.clone(), fix: m.guess.clone(), category: "spelling".into(),
            severity: "error".into(), hint: "Check how this word is spelled.".into(),
            explanation: format!("\"{}\" isn't in the dictionary; \"{}\" is the closest word.", m.word, m.guess),
            action: inmargin_core::Action::None,
        })
        .collect()
}

pub fn spawn(app: AppHandle, state: Shared) {
    watch_return();
    // A bug in one tick must not stop InMargin: the loop starts again (the panic is in panic.log, see lib.rs), from no
    // field, so whatever state it was in is dropped.
    std::thread::Builder::new()
        .name("engine".into())
        .spawn(move || loop {
            let (a, s) = (app.clone(), state.clone());
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| follow(a, s))).is_err() {
                let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                s.current = None;
                s.card = None;
                s.applying = false;
                drop(s);
                std::thread::sleep(Duration::from_secs(1));
            }
        })
        .expect("engine thread");
}

/// The loop itself: never returns, except by a panic.
fn follow(app: AppHandle, state: Shared) {
    {
        let own = std::process::id() as i32;
        let mut cfg = config::load();
        let mut cfg_at = Instant::now();
        let mut last_flush = Instant::now() - Duration::from_secs(60);
        let mut tray_set = false;
        loop {
            std::thread::sleep(TICK);
            if cfg_at.elapsed() > Duration::from_secs(1) {
                let was = cfg.paused;
                cfg = config::load();
                cfg_at = Instant::now();
                if was != cfg.paused || !tray_set {
                    crate::show_paused(&app, cfg.paused);
                    tray_set = true;
                }
                crate::show_account(&cfg);
            }
            let signed_in = cfg.refresh_token.is_some() || cfg.access_token.is_some();
            if signed_in && last_flush.elapsed() > Duration::from_secs(20) && api::pending() > 0 {
                last_flush = Instant::now();
                tauri::async_runtime::spawn(async { api::flush().await; });
            }
            let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            s.trusted = ax::is_trusted();
            s.signed_in = signed_in;
            s.paused = cfg.paused;
            let reason = if !s.trusted {
                "Accessibility permission is off"
            } else if cfg.paused {
                "paused"
            } else if !signed_in {
                "not signed in"
            } else {
                ""
            };
            if !reason.is_empty() {
                s.idle_reason = reason.into();
                s.current = None;
                s.card = None;
                drop(s);
                paint(&app, &state);
                continue;
            }
            // Our own windows in front (a click on the card), or a fix being written: keep everything as it is.
            if s.applying || ax::frontmost_pid() == Some(own) {
                drop(s);
                hover(&app, &state);
                continue;
            }
            let now = Instant::now();
            let focus = ax::focus();
            let usable = focus.as_ref().filter(|(f, _)| f.text.is_some() && !f.secure && !cfg.excluded.contains(&f.bundle) && f.pid != own);
            let Some((f, el)) = usable.cloned() else {
                s.idle_reason = match &focus {
                    None => "nothing focused".into(),
                    Some((f, _)) if f.secure => "password field".into(),
                    Some((f, _)) if cfg.excluded.contains(&f.bundle) => format!("{} is excluded", f.bundle),
                    Some((f, _)) => format!("not a text field ({} in {})", f.role, f.bundle),
                };
                s.current = None;
                s.card = None;
                drop(s);
                paint(&app, &state);
                continue;
            };
            s.idle_reason.clear();
            let text = f.text.clone().unwrap_or_default();
            let same = s.current.as_ref().is_some_and(|c| c.focus.id == f.id);
            if same {
                let c = s.current.as_mut().unwrap();
                let typed = c.field.text() != text;
                let (role, lang) = (c.focus.role.clone(), c.language.clone());
                let sent = c.field.update(&text, now);
                if typed {
                    if let Some(l) = language_of(&text) {
                        c.language = Some(l);
                    }
                }
                if typed && s.card.as_ref().is_some_and(|k| k.mode == CardMode::Issue) {
                    s.card = None;
                }
                let c = s.current.as_mut().unwrap();
                c.focus = f.clone();
                c.el = el;
                if let Some(sent) = sent {
                    s.card = None;
                    if worth_remembering(&mut s, &sent, &role, now) {
                        api::remember(&sent, &f.bundle, lang.as_deref());
                        s.sent += 1;
                        last_flush = Instant::now();
                        tauri::async_runtime::spawn(async { api::flush().await; });
                    }
                }
            } else {
                // Some apps put a new element in after sending: the same app, the same place, now empty.
                if let Some(old) = s.current.take() {
                    let replaced = old.focus.pid == f.pid && old.focus.frame == f.frame && text.trim().is_empty();
                    if replaced {
                        let lang = old.language.clone();
                        let mut field = old.field;
                        if let Some(sent) = field.update("", now) {
                            if worth_remembering(&mut s, &sent, &old.focus.role, now) {
                                api::remember(&sent, &f.bundle, lang.as_deref());
                                s.sent += 1;
                            }
                        }
                    }
                }
                s.card = None;
                let field = Field::new(&text, now - DEBOUNCE, DEBOUNCE);
                s.current = Some(Current { language: language_of(&text), focus: f.clone(), el, field, rects: Vec::new() });
            }
            // A pause in typing: check.
            let c = s.current.as_mut().unwrap();
            let due = c.field.due(now);
            // Already checked lately (the same words, here or in another field): the answer again, no call.
            let cached = due.as_ref().and_then(|t| s.cache.get(t).filter(|(at, _, _)| at.elapsed() < CACHE_FOR).map(|(_, i, r)| (i.clone(), r.clone())));
            let c = s.current.as_mut().unwrap();
            if let (Some(t), Some((issues, rewrite))) = (due.as_ref(), cached) {
                c.field.checked(t, issues, rewrite);
                c.rects = c.field.open_issues().map(|(n, i)| (n, c.el.bounds(i.start, i.end))).collect();
            } else if let Some(t) = due {
                let (st, id, bundle) = (state.clone(), f.id, f.bundle.clone());
                let app2 = app.clone();
                let detected = c.language.clone();
                tauri::async_runtime::spawn(async move {
                    let r = api::check(&t, &bundle, detected.as_deref()).await;
                    // The spell checker's typos the model didn't already cover, in the text's language.
                    let lang = r.as_ref().map(|r| r.language.clone()).unwrap_or_default();
                    let typos = if r.is_ok() && lang.len() == 2 { spelling(&app2, &t, &lang) } else { Vec::new() };
                    let mut s = st.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    match r {
                        Ok(mut r) => {
                            s.last_check = Some((r.model.clone(), r.took_ms));
                            s.last_error = None;
                            for typo in typos {
                                if !r.issues.iter().any(|i| typo.start < i.end && typo.end > i.start) {
                                    r.issues.push(typo);
                                }
                            }
                            r.issues.sort_by_key(|i| i.start);
                            if s.cache.len() > 200 {
                                s.cache.retain(|_, (at, _, _)| at.elapsed() < CACHE_FOR);
                            }
                            s.cache.insert(t.clone(), (Instant::now(), r.issues.clone(), r.rewrite.clone()));
                            if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
                                c.field.checked(&t, r.issues, r.rewrite);
                                // Placed now, so the underlines and the badge's count appear together.
                                c.rects = c.field.open_issues().map(|(n, i)| (n, c.el.bounds(i.start, i.end))).collect();
                            }
                        }
                        Err(e) => {
                            s.last_error = Some(e.to_string());
                            if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
                                c.field.check_failed();
                            }
                        }
                    }
                    drop(s);
                    paint(&app2, &st);
                });
            }
            // Where the open issues are now (the text may have scrolled).
            let rects: Vec<(usize, Vec<Rect>)> = c.field.open_issues().map(|(n, i)| (n, c.el.bounds(i.start, i.end))).collect();
            c.rects = rects;
            drop(s);
            hover(&app, &state);
            paint(&app, &state);
        }
    }
}

/// Which issue is under the mouse; shows or hides the card for it.
fn hover(app: &AppHandle, state: &Shared) {
    let (mx, my) = ax::mouse();
    let down = ax::mouse_down();
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let clicked = down && !s.mouse_was_down;
    s.mouse_was_down = down;
    let over = s.current.as_ref().and_then(|c| {
        c.rects.iter().find(|(_, rs)| rs.iter().any(|r| Rect { x: r.x - 1.0, y: r.y - 2.0, w: r.w + 2.0, h: r.h + 6.0 }.contains(mx, my))).map(|(n, rs)| (*n, rs[0]))
    });
    let on_card = s.card.as_ref().is_some_and(|c| c.rect.contains(mx, my));
    let on_badge = s.badge_rect.is_some_and(|b| b.contains(mx, my));
    if clicked && !on_card && !on_badge {
        // A click on an underline pins its card; anywhere else closes what is open.
        s.card = over.map(|(n, r)| Card::issue(n, r, true));
    } else if let Some(card) = s.card.as_mut() {
        if card.mode == CardMode::Panel {
            // The panel stays until the badge is clicked again, a click elsewhere, or the field changes.
        } else if on_card || over.map(|o| o.0) == card.issue {
            card.left_at = None;
        } else if let Some((n, r)) = over {
            *card = Card::issue(n, r, false);
        } else if !card.pinned && card.left_at.get_or_insert_with(Instant::now).elapsed() > CARD_GRACE {
            s.card = None;
        }
    } else if let Some((n, r)) = over {
        s.card = Some(Card::issue(n, r, false));
    }
    drop(s);
    show_card(app, state);
}

/// Moves the card to the next (+1) or previous (-1) open issue, pinned; with no card, opens the one at the caret, or
/// the first. Shortcuts and the card's arrows.
pub fn nav(state: &Shared, dir: i32) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(c) = s.current.as_ref() else { return };
    let placed: Vec<(usize, Rect)> = c.rects.iter().filter_map(|(n, rs)| rs.first().map(|r| (*n, *r))).collect();
    if placed.is_empty() {
        return;
    }
    let caret = c.focus.selection.map(|(a, _)| a);
    let at = s.card.as_ref().filter(|k| k.mode == CardMode::Issue).and_then(|k| k.issue).and_then(|n| placed.iter().position(|(k, _)| *k == n));
    let next = match at {
        Some(i) => (i as i32 + dir).rem_euclid(placed.len() as i32) as usize,
        None => caret.and_then(|p| c.field.issue_at(p)).and_then(|n| placed.iter().position(|(k, _)| *k == n)).unwrap_or(0),
    };
    let (n, r) = placed[next];
    s.card = Some(Card::issue(n, r, true));
}

pub fn card_view(s: &State) -> Option<CardView> {
    let card = s.card.as_ref()?;
    let c = s.current.as_ref()?;
    let issues = visible_issues(&c.field);
    let issue = card.issue.and_then(|n| issues.iter().find(|(k, _)| *k == n).cloned());
    if card.mode == CardMode::Issue && issue.is_none() {
        return None;
    }
    let position = (card.issue.and_then(|n| issues.iter().position(|(k, _)| *k == n)).map_or(0, |p| p + 1), issues.len());
    Some(CardView {
        mode: card.mode, issue, position, issues, rewrite: c.field.rewrite.clone(), status: c.field.status(), app: c.focus.bundle.clone(),
        app_name: ax::name_of(c.focus.pid), pinned: card.pinned, text: c.field.text().to_string(),
    })
}

fn show_card(app: &AppHandle, state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let view = card_view(&s);
    let key = serde_json::to_string(&(&view, s.card.as_ref().map(|c| (c.rect.x as i64, c.rect.y as i64)))).unwrap_or_default();
    if key == s.carded {
        return;
    }
    s.carded = key;
    let rect = s.card.as_ref().map(|c| c.rect);
    drop(s);
    let Some(w) = app.get_webview_window("card") else { return };
    match (view, rect) {
        (Some(v), Some(r)) => {
            place(&w, r);
            let _ = app.emit_to("card", "card", &v);
            reveal(&w);
            // Windows: above the badge, which may have been shown after it.
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                ax::show_no_activate(h.0 as isize);
            }
        }
        _ => {
            let _ = w.hide();
        }
    }
}

/// The card's height, as its page measured it: placed again, since it may now flip above.
pub fn card_height(app: &AppHandle, state: &Shared, h: f64) {
    let rect = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).card.as_mut().map(|c| {
        c.rect = fit(c.mode, c.anchor, h);
        c.rect
    });
    if let (Some(r), Some(w)) = (rect, app.get_webview_window("card")) {
        place(&w, r);
    }
}

pub fn paint_now(s: &State) -> Paint {
    let Some(c) = s.current.as_ref() else {
        return Paint { visible: false, frame: Rect::default(), status: Status::Idle, open: 0, soft: false, marks: Vec::new(), rewrite: false };
    };
    let hovered = s.card.as_ref().filter(|k| k.mode == CardMode::Issue).and_then(|k| k.issue);
    let marks = c
        .rects
        .iter()
        .filter(|(_, rs)| !rs.is_empty())
        .filter_map(|(n, rs)| {
            let i = c.field.issues().get(*n)?;
            Some(Mark { n: *n, severity: i.severity.clone(), category: i.category.clone(), rects: rs.clone(), hovered: hovered == Some(*n) })
        })
        .collect();
    Paint {
        visible: c.focus.frame.is_some(),
        frame: c.focus.frame.unwrap_or_default(),
        status: c.field.status(),
        // Every open issue counts, drawn or not: an app may not say where some words are, they are still there.
        open: c.field.open_issues().count(),
        soft: c.field.open_issues().all(|(_, i)| i.severity == "suggestion"),
        marks,
        rewrite: c.field.rewrite.is_some(),
    }
}

/// Tells the overlay and the badge what to draw, when it changed.
/// Puts one of our windows exactly on a rectangle in the Accessibility API's coordinates (points, origin at the top
/// left of the main screen). Done on the NSWindow itself: Tauri's logical positions go through one monitor's scale,
/// which is wrong with monitors of different scales side by side.
pub fn place(w: &tauri::WebviewWindow, r: Rect) {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let Ok(ns) = w.ns_window() else { return };
        let ns = ns as usize;
        let _ = w.run_on_main_thread(move || unsafe {
            let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
            let main: *mut AnyObject = msg_send![screens, firstObject];
            if main.is_null() {
                return;
            }
            let f: NSRect = msg_send![main, frame];
            let frame = NSRect::new(NSPoint::new(r.x, f.size.height - r.y - r.h), NSSize::new(r.w.max(1.0), r.h.max(1.0)));
            let _: () = msg_send![ns as *mut AnyObject, setFrame: frame, display: true];
        });
    }
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        ax::place_window(h.0 as isize, r);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = w.set_position(tauri::LogicalPosition::new(r.x, r.y));
        let _ = w.set_size(tauri::LogicalSize::new(r.w, r.h));
    }
}

/// Where one of our windows really is, in the same coordinates as `place` (None when hidden).
pub fn frame_of(w: &tauri::WebviewWindow) -> Option<Rect> {
    if !w.is_visible().unwrap_or(false) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        use objc2_foundation::NSRect;
        let ns = w.ns_window().ok()? as usize;
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = w.run_on_main_thread(move || unsafe {
            let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
            let main: *mut AnyObject = msg_send![screens, firstObject];
            let f: NSRect = msg_send![main, frame];
            let r: NSRect = msg_send![ns as *mut AnyObject, frame];
            let _ = tx.send(Rect { x: r.origin.x, y: f.size.height - r.origin.y - r.size.height, w: r.size.width, h: r.size.height });
        });
        rx.recv_timeout(Duration::from_millis(500)).ok()
    }
    #[cfg(windows)]
    {
        w.hwnd().ok().and_then(|h| ax::window_frame(h.0 as isize))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    None
}

/// Clicks on this window don't make our app active, so the app being written in keeps the keyboard and its
/// selection (what a non-activating panel does). AppKit's private `_setPreventsActivation:`; where it is missing, the
/// commands give the focus back after a click instead (`refocus`).
pub fn non_activating(w: &tauri::WebviewWindow) {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::{AnyObject, Bool, Sel};
        use objc2::{msg_send, sel};
        let Ok(ns) = w.ns_window() else { return };
        let ns = ns as usize;
        let _ = w.run_on_main_thread(move || unsafe {
            let ns = ns as *mut AnyObject;
            let sel: Sel = sel!(_setPreventsActivation:);
            let responds: Bool = msg_send![ns, respondsToSelector: sel];
            if responds.as_bool() {
                let _: () = msg_send![ns, _setPreventsActivation: Bool::YES];
            }
        });
    }
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        ax::no_activate(h.0 as isize);
    }
}

/// Shows one of our floating windows without making it key: the keyboard stays with the app being written in.
pub fn reveal(w: &tauri::WebviewWindow) {
    if w.is_visible().unwrap_or(false) {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(ns) = w.ns_window() else { return };
        let ns = ns as usize;
        let _ = w.run_on_main_thread(move || unsafe {
            let ns = ns as *mut objc2::runtime::AnyObject;
            let _: () = objc2::msg_send![ns, orderFrontRegardless];
        });
    }
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        ax::show_no_activate(h.0 as isize);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = w.show();
}

pub fn paint(app: &AppHandle, state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let p = paint_now(&s);
    let key = serde_json::to_string(&p).unwrap_or_default();
    if key == s.painted {
        return;
    }
    s.painted = key;
    drop(s);
    let (overlay, badge) = (app.get_webview_window("overlay"), app.get_webview_window("badge"));
    if !p.visible {
        state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).badge_rect = None;
        if let Some(w) = overlay {
            let _ = w.hide();
        }
        if let Some(w) = badge {
            let _ = w.hide();
        }
        return;
    }
    let f = p.frame;
    // The overlay covers the field with room below the last line for the underline.
    if let Some(w) = overlay {
        place(&w, Rect { x: f.x, y: f.y, w: f.w, h: f.h + 6.0 });
        let _ = app.emit_to("overlay", "paint", &p);
        reveal(&w);
    }
    if let Some(w) = badge {
        const W: f64 = 34.0;
        const H: f64 = 22.0;
        let r = Rect { x: f.x + f.w - W - 4.0, y: f.y + f.h - H - 4.0, w: W, h: H };
        state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).badge_rect = Some(r);
        place(&w, r);
        let _ = app.emit_to("badge", "paint", &p);
        reveal(&w);
    }
}
