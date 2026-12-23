// The loop that follows the focused text field of the app in front, ten times a second: reads its text, keeps the
// field's issues on their words (inmargin_core::Field), asks the server for a check after a pause in typing, finds
// where each issue is on screen, and tells the windows what to draw. A field that empties after holding text was
// sent: it goes to the memory.
use crate::{api, config, dictionary, i18n};
use inmargin_ax::{self as ax, Element, Focus, Rect};
use inmargin_core::{Field, Issue, Status};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// How long a check's answer is reused for the same text.
const CACHE_FOR: Duration = Duration::from_secs(30 * 60);
const TICK: Duration = Duration::from_millis(100);
/// How long an app may show no focused field (it was busy, or drew itself again) before what is shown for it goes.
const BLINK: Duration = Duration::from_millis(600);
/// How long what was done in a field is kept while the person is elsewhere, and in how many.
const PARKED_FOR: Duration = Duration::from_secs(30 * 60);
const PARKED: usize = 8;
/// How long the card stays after the mouse leaves its issue (time to reach the card).
const CARD_GRACE: Duration = Duration::from_millis(450);

pub const CARD_W: f64 = 348.0;
/// How long Margo is glad, once the last mistake is gone.
const SMILE: Duration = Duration::from_millis(2600);

pub struct Current {
    /// The text's language, detected on the device ("en", "pt"…); None while too short to tell.
    pub language: Option<String>,
    pub focus: Focus,
    pub el: Element,
    /// The site the field is on, in a browser ("docs.google.com"): only the host, never the address.
    pub site: Option<String>,
    /// The sign-in this field was read under: its checks, its card's requests and what it sends belong to it.
    pub origin: config::Origin,
    pub field: Field,
    /// Where each open issue is on screen: (issue index, one rect per line).
    pub rects: Vec<(usize, Vec<Rect>)>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CardMode {
    Issue,
    Panel,
    /// Answers to the conversation, to choose from.
    Reply,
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
    /// The app didn't take a fix: the panel says so.
    pub refused: bool,
}

impl Card {
    pub fn issue(n: usize, anchor: Rect, pinned: bool) -> Card {
        Card { mode: CardMode::Issue, issue: Some(n), anchor, rect: fit(CardMode::Issue, anchor, 140.0), left_at: None, pinned, refused: false }
    }
    pub fn panel(field: Rect) -> Card {
        Card { mode: CardMode::Panel, issue: None, anchor: field, rect: fit(CardMode::Panel, field, 320.0), left_at: None, pinned: true, refused: false }
    }
    pub fn reply(field: Rect) -> Card {
        Card { mode: CardMode::Reply, ..Card::panel(field) }
    }
}

/// Where a card of height `h` goes: an issue's card under its words (left edges near), the panel under the field
/// (right edges on the badge's). Flipped above when the screen ends first, and kept inside the screen sideways.
pub fn fit(mode: CardMode, anchor: Rect, h: f64) -> Rect {
    let (mut x, below) = match mode {
        CardMode::Issue => (anchor.x - 18.0, anchor.y + anchor.h + 6.0),
        CardMode::Panel | CardMode::Reply => (anchor.x + anchor.w - CARD_W, anchor.y + anchor.h + 6.0),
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
    // The screen's usable part (without the menu bar, the Dock, the taskbar), and a margin inside it: a card can't be
    // moved, so none of it may end up out of reach. Below when it fits, else above; when neither fits, the side with
    // more room, the card shortened to it (its page scrolls).
    const MARGIN: f64 = 16.0;
    let (top, bottom) = (scr.y + MARGIN, scr.y + scr.h - MARGIN);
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
    x = x.clamp(scr.x + MARGIN / 2.0, (scr.x + scr.w - CARD_W - MARGIN / 2.0).max(scr.x + MARGIN / 2.0));
    Rect { x, y, w: CARD_W, h }
}

/// How long "Paused in Slack" stays, with its Undo.
const NOTICE_FOR: Duration = Duration::from_secs(12);

/// An app was just paused from its panel: the card says so, and how to undo it, while that app is in front.
#[derive(Clone, Serialize)]
pub struct Notice {
    mode: &'static str,
    app: String,
    app_name: String,
    /// A site was paused, not the app.
    site: Option<String>,
    /// That site as people write it ("münchen.de").
    site_name: Option<String>,
    #[serde(skip)]
    pid: i32,
    #[serde(skip)]
    anchor: Rect,
    #[serde(skip)]
    rect: Rect,
    #[serde(skip)]
    until: Instant,
}

impl Notice {
    pub fn paused(app: &str, app_name: &str, site: Option<&str>, pid: i32, anchor: Rect) -> Notice {
        Notice {
            mode: "paused", app: app.into(), app_name: app_name.into(), site: site.map(Into::into),
            site_name: site.map(inmargin_core::site::shown), pid, anchor,
            rect: fit(CardMode::Panel, anchor, 120.0), until: Instant::now() + NOTICE_FOR,
        }
    }
}

#[derive(Default)]
pub struct State {
    pub current: Option<Current>,
    pub card: Option<Card>,
    pub notice: Option<Notice>,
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
    /// The field's window is being dragged or resized: nothing is shown until the button is let go, since what we draw
    /// would trail behind, over other windows.
    moving: bool,
    /// Checks of texts seen lately (by text): coming back to a field, or to the same words, needs no new check.
    cache: std::collections::HashMap<String, (Instant, Vec<inmargin_core::Issue>, Option<String>, Option<String>)>,
    /// What was sent lately (a hash of the text, when): the same text again is not remembered twice.
    recent: Vec<(u64, Instant)>,
    /// The pages' last JavaScript errors.
    pub page_errors: Vec<String>,
    /// Where the badge is (a click there is the badge's, not "elsewhere").
    pub badge_rect: Option<Rect>,
    /// Fields left a while ago, as they were: coming back, what was ignored stays ignored.
    parked: Vec<(u64, Instant, Field)>,
    /// Since when the app in front shows no field.
    blank_since: Option<Instant>,
    /// Why nothing is shown, for the settings window and tests.
    pub idle_reason: String,
    /// The app in front (not ours): its process, its id and its name. The panel under the menu-bar icon speaks of it.
    pub front: Option<(i32, String, String)>,
    /// The sign-in everything held here belongs to (the field, the card, the checks seen).
    pub origin: Option<config::Origin>,
    /// The writer's dictionary (this sign-in's), and how many times it changed: a check asked under another one is
    /// dropped.
    dictionary: Vec<dictionary::Term>,
    dictionary_version: u64,
    /// The settings, as of the last tick.
    pub cfg: config::Config,
    /// The field that had something open, until nothing is: then Margo smiles, for a moment.
    had_open: Option<u64>,
    smile: Option<Instant>,
    /// A field that didn't take a fix by itself: its fixes wait for a click.
    auto_off: Option<u64>,
    /// One of our own windows (Settings, the welcome) is over the field: nothing is drawn on top of it.
    covered: bool,
    /// How wide "Help me reply" is, as its page measured it.
    pub pill: Option<f64>,
    /// What was last painted, to emit only changes.
    painted: String,
    carded: String,
    /// The field whose check ⌃⌥I asked for: checked now, whatever its length or the `check` setting.
    pub asked: Option<u64>,
    /// Apps whose one-line fields were seen sending messages (WhatsApp's composer): a short text there is a message,
    /// not a form's entry.
    chats: std::collections::HashSet<String>,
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
    /// What sits in the field's corner.
    pub corner: Corner,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Corner {
    #[default]
    Nothing,
    /// Without Margo: how many, a check mark, a spinner.
    Count,
    Ok,
    Checking,
    Failed,
    /// Margo: something is wrong; it could land badly; nothing left.
    Found,
    Worry,
    Good,
    /// "Help me reply", in an empty message field.
    Reply,
}

#[derive(Serialize, Clone)]
pub struct Mark {
    pub n: usize,
    pub severity: String,
    pub category: String,
    pub rects: Vec<Rect>,
    pub hovered: bool,
    /// Fixed by itself: can be undone.
    pub auto: bool,
}

#[derive(Serialize, Clone)]
pub struct CardView {
    pub mode: CardMode,
    pub issue: Option<(usize, Issue)>,
    /// Which of the open issues it is, 1-based, and how many there are.
    pub position: (usize, usize),
    pub issues: Vec<(usize, Issue)>,
    /// What "Add to dictionary" adds, for the issues that can be a name or a term.
    pub terms: std::collections::BTreeMap<usize, String>,
    pub rewrite: Option<String>,
    /// How the text sounds.
    pub tone: Option<String>,
    /// A hint comes before the answer.
    pub hint: bool,
    /// An answer can be drafted here from the conversation above.
    pub can_reply: bool,
    pub status: Status,
    pub app: String,
    pub app_name: String,
    /// The site the field is on, when it can be paused on its own.
    pub site: Option<String>,
    /// That site as people write it ("münchen.de").
    pub site_name: Option<String>,
    pub pinned: bool,
    pub refused: bool,
    /// The field's text (the panel builds versions of it).
    pub text: String,
    /// What a version is for: this sign-in, this field, this text, this dictionary (`target`). A version asked for another is dropped.
    pub target: String,
}

/// The sign-in, the field, its text and the dictionary it was read with, as one key: a version of the text (asked of the server, which takes a while) is
/// offered and written only while it is still this.
pub fn target(c: &Current) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (c.field.text(), c.field.dictionary_changes).hash(&mut h);
    format!("{}:{:x}:{:x}", c.origin.session, c.focus.id, h.finish())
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
        let _ = config::update(|c| c.sees_return = true);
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
    remembered(&mut s.recent, sent, role, was_sent(), return_just_pressed(), now)
}

/// The decision itself, given what the key watcher saw: `sent` (emptied right after Return or a click on a button, or
/// on a Mac that can't show keys) and `just_returned`. Keeps the recent texts' hashes in `recent`.
fn remembered(recent: &mut Vec<(u64, Instant)>, sent: &inmargin_core::Sent, role: &str, was_sent: bool, just_returned: bool, now: Instant) -> bool {
    use std::hash::{Hash, Hasher};
    let message_box = role == "AXTextArea" || (TEXT_FIELDS.contains(&role) && just_returned);
    if !was_sent || !message_box || inmargin_core::text::words(&sent.text) < 3 {
        return false;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    sent.text.trim().hash(&mut h);
    let h = h.finish();
    recent.retain(|(_, at)| now.duration_since(*at) < Duration::from_secs(12 * 3600));
    if recent.iter().any(|(x, _)| *x == h) {
        return false;
    }
    recent.push((h, now));
    true
}

/// The language a text is in, when there are a few words to go on ("en", "pt"…): any language is checked.
fn language_of(text: &str) -> Option<String> {
    (inmargin_core::text::words(text) >= 4).then(|| ax::language(text)).flatten().map(|l| l.split(['-', '_']).next().unwrap_or("").to_string())
}

/// Words the macOS spell checker doesn't know, as issues: typos a language model can let through. Names (capitalized),
/// code, links and handles are left alone. Asked on the main thread (AppKit).
fn spelling(app: &AppHandle, text: &str, lang: &str) -> Vec<inmargin_core::Issue> {
    let told_in = config::load().hint_language;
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
            severity: "error".into(), hint: i18n::tf_in(&told_in, "d_spell_hint", &[]),
            explanation: i18n::tf_in(&told_in, "d_spell_why", &[("word", &m.word), ("fix", &m.guess)]),
            action: inmargin_core::Action::None, auto: false, guess: true,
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

/// Where the focused field comes from: the Accessibility API or UI Automation (`Ax`); tests count what is read.
pub trait Source {
    type El: Clone;
    fn front(&self) -> Option<i32>;
    fn bundle(&self, pid: i32) -> String;
    /// Identifies the app's focused element; reads nothing of its value.
    fn field(&self, pid: i32) -> Option<(ax::Field, Self::El)>;
    /// The page it is on, in a browser; reads nothing of its value.
    fn page(&self, f: &ax::Field, el: &Self::El) -> ax::Page;
    /// Reads its text and selection.
    fn read(&self, f: &ax::Field, el: &Self::El) -> Focus;
}

/// The last field's page and when it was asked: walking up a page's tree each tick costs, and a page doesn't change
/// under a field (another page is another field).
static PAGE: std::sync::Mutex<Option<(u64, Instant, ax::Page)>> = std::sync::Mutex::new(None);
const PAGE_FOR: Duration = Duration::from_secs(1);

pub struct Ax;

impl Source for Ax {
    type El = Element;
    fn front(&self) -> Option<i32> {
        ax::frontmost_pid()
    }
    fn bundle(&self, pid: i32) -> String {
        ax::bundle_of(pid)
    }
    fn field(&self, pid: i32) -> Option<(ax::Field, Element)> {
        ax::field(pid)
    }
    fn page(&self, f: &ax::Field, el: &Element) -> ax::Page {
        let mut g = PAGE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, _, p)) = g.as_ref().filter(|(id, at, _)| *id == f.id && at.elapsed() < PAGE_FOR) {
            return p.clone();
        }
        let p = el.page();
        *g = Some((f.id, Instant::now(), p.clone()));
        p
    }
    fn read(&self, f: &ax::Field, el: &Element) -> Focus {
        el.read(f)
    }
}

pub enum Capture<E> {
    /// Nothing read, and why.
    Idle(String),
    /// Our own window is in front (a click on the card): leave everything as it is.
    Own,
    /// What was read, and the site it is on (in a browser).
    Read(Focus, E, Option<String>),
}

/// The capture policy, applied before anything in a field is read: nothing while paused; then the app (ours, or one
/// excluded) before its focused element is even asked for; then, in a browser, the site (one excluded, or a page
/// whose address can't be had while some are); then the field (a password field, or one that couldn't be told apart
/// from one) before its value is. Only a text field that passes all of it is read.
/// A page of our own web app: the same origin as `web_url` (scheme, host and port).
fn ours(page: &str, cfg: &config::Config) -> bool {
    match (url::Url::parse(page), url::Url::parse(&cfg.web_url())) {
        (Ok(p), Ok(w)) => p.origin() == w.origin(),
        _ => false,
    }
}

pub fn capture<S: Source>(src: &S, cfg: &config::Config, own: i32) -> Capture<S::El> {
    if cfg.paused {
        return Capture::Idle("paused".into());
    }
    let Some(pid) = src.front() else { return Capture::Idle("nothing focused".into()) };
    if pid == own {
        return Capture::Own;
    }
    let bundle = src.bundle(pid);
    if cfg.excluded.contains(&bundle) {
        return Capture::Idle(format!("this app is excluded ({bundle})"));
    }
    let Some((f, el)) = src.field(pid) else { return Capture::Idle("nothing focused".into()) };
    let site = if config::is_browser(&bundle) {
        match src.page(&f, &el) {
            ax::Page::Url(u) => {
                // Our own web app checks its fields itself (its "try it" box): a second checker there doubles
                // Margo and the underlines.
                if ours(&u, cfg) {
                    return Capture::Idle("our own web app".into());
                }
                let site = inmargin_core::site::of(&u);
                if let Some(x) = site.as_deref().and_then(|h| inmargin_core::site::excluded(h, &cfg.excluded_sites)) {
                    return Capture::Idle(format!("this site is excluded ({x})"));
                }
                site
            }
            ax::Page::Unknown if !cfg.excluded_sites.is_empty() => return Capture::Idle("can't tell which site this is".into()),
            _ => None,
        }
    } else {
        None
    };
    match f.secure {
        ax::Secure::Yes => return Capture::Idle("password field".into()),
        ax::Secure::Unknown => return Capture::Idle("can't tell whether it's a password field".into()),
        ax::Secure::No => {}
    }
    if !f.is_text {
        return Capture::Idle(format!("not a text field ({} in {})", f.role, f.bundle));
    }
    let focus = src.read(&f, &el);
    if focus.text.is_none() {
        return Capture::Idle(format!("not a text field ({} in {})", focus.role, focus.bundle));
    }
    Capture::Read(focus, el, site)
}

/// Why an app that is only busy looks as if it had no field.
const BLINKS: [&str; 2] = ["nothing focused", "can't tell whether it's a password field"];

/// Why nothing is followed before even looking, or "".
fn gate(trusted: bool, paused: bool, signed_in: bool) -> &'static str {
    if !trusted {
        "Accessibility permission is off"
    } else if paused {
        "paused"
    } else if !signed_in {
        "not signed in"
    } else {
        ""
    }
}

/// Shows nothing, and says why.
fn idle(app: &AppHandle, state: &Shared, why: &str) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.idle_reason = why.into();
    // Left for another field or app: kept for coming back. Paused, or not to be read any more: nothing is kept.
    let same_app = s.current.as_ref().is_some_and(|c| Some(c.focus.pid) == ax::frontmost_pid());
    if s.paused || !s.signed_in || (same_app && ["excluded", "which site"].iter().any(|w| why.contains(w))) {
        s.current = None;
        s.parked.clear();
    } else {
        s.park();
    }
    s.parked.retain(|(_, at, _)| at.elapsed() < PARKED_FOR);
    s.card = None;
    drop(s);
    paint(app, state);
    show_card(app, state);
}

/// Places the open issues of field `id` on screen. Asks the app outside the lock, and keeps the answer only if the
/// field is still the same, with the same text: what was measured is what is shown.
fn locate_issues(state: &Shared, id: u64) {
    let job = {
        let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        s.current.as_ref().filter(|c| c.focus.id == id).map(|c| {
            (c.el.clone(), c.field.text().to_string(), c.field.marked().map(|(n, i)| (n, i.start, i.end)).collect::<Vec<_>>())
        })
    };
    let Some((el, text, open)) = job else { return };
    // The field moved on while it was measured: the next tick, in a moment, places them.
    let ranges: Vec<(usize, usize)> = open.iter().map(|&(_, a, b)| (a, b)).collect();
    let found = if open.is_empty() { Some(Vec::new()) } else { el.bounds_all(&text, &ranges) };
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let (Some(found), Some(c)) = (found, s.current.as_mut().filter(|c| c.focus.id == id && c.field.text() == text)) {
        // Another answer may have come meanwhile: each place goes to the issue that is there now.
        c.rects = open.iter().zip(found).filter_map(|((_, a, b), r)| Some((c.field.marked().find(|(_, i)| (i.start, i.end) == (*a, *b))?.0, r))).collect();
    }
}

/// Which words each issue of a field is about, to find it again when the list changes.
fn spans(f: &Field) -> Vec<(usize, usize)> {
    f.issues().iter().map(|i| (i.start, i.end)).collect()
}

impl State {
    /// Leaves the field, keeping what was done in it for when the person is back.
    fn park(&mut self) {
        let Some(c) = self.current.take() else { return };
        self.parked.retain(|(id, at, _)| *id != c.focus.id && at.elapsed() < PARKED_FOR);
        if self.parked.len() >= PARKED {
            self.parked.remove(0);
        }
        self.parked.push((c.focus.id, Instant::now(), c.field));
    }

    /// The field `id` as it was left, if it still holds the same text.
    fn unpark(&mut self, id: u64, text: &str, now: Instant) -> Option<Field> {
        let n = self.parked.iter().position(|(p, ..)| *p == id)?;
        let (_, at, mut field) = self.parked.remove(n);
        if at.elapsed() >= PARKED_FOR || !inmargin_core::text::alike(field.text(), text) {
            return None;
        }
        field.update(text, now);
        field.resume(now);
        Some(field)
    }

    /// The issues of the current field are listed anew (an answer came): the places on screen and the open card follow
    /// theirs, or a click on the card would act on another one.
    fn follow_issues(&mut self, was: &[(usize, usize)]) {
        let Some(c) = self.current.as_mut() else { return };
        let is = |n: usize| was.get(n).and_then(|span| c.field.marked().find(|(_, i)| (i.start, i.end) == *span)).map(|(k, _)| k);
        let rects = c.rects.iter().filter_map(|(n, r)| Some((is(*n)?, r.clone()))).collect();
        let card = self.card.as_ref().filter(|k| k.mode == CardMode::Issue).map(|k| k.issue.and_then(is));
        c.rects = rects;
        match card {
            Some(None) => self.card = None,
            Some(n) => self.card.iter_mut().for_each(|k| k.issue = n),
            None => {}
        }
    }

    /// Typos the system's spell checker found in `t`, shown while the server still reads it.
    fn typos(&mut self, id: u64, origin: &config::Origin, version: u64, t: &str, typos: &[Issue]) -> bool {
        if !self.takes(origin) || version != self.dictionary_version {
            return false;
        }
        let terms = self.terms();
        let found: Vec<Issue> = typos.iter().filter(|i| !inmargin_core::dictionary::alters(t, i, &terms)).cloned().collect();
        let Some(c) = self.current.as_mut().filter(|c| c.focus.id == id && !found.is_empty()) else { return false };
        let was = spans(&c.field);
        c.field.typos(t, found);
        self.follow_issues(&was);
        true
    }

    /// Another sign-in (account, workspace, server) than the one everything here was read under: all of it goes —
    /// the field, its card, the checks seen, the texts sent — and nothing of it is shown, checked or sent as the new
    /// one. True when it changed.
    pub fn switch(&mut self, now: Option<&config::Origin>) -> bool {
        let same = match (&self.origin, now) {
            (Some(a), Some(b)) => a.same_sign_in(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.current = None;
            self.parked.clear();
            self.card = None;
            self.cache.clear();
            self.recent.clear();
            self.last_check = None;
            self.last_error = None;
            self.dictionary = now.map(dictionary::load).unwrap_or_default();
            self.dictionary_version += 1;
        }
        self.origin = now.cloned();
        !same
    }

    /// Whether work begun under `origin` (a read, a check) still belongs here: the same sign-in is current.
    fn takes(&self, origin: &config::Origin) -> bool {
        self.origin.as_ref().is_some_and(|o| o.same_sign_in(origin))
    }

    pub fn dictionary(&self) -> &[dictionary::Term] {
        &self.dictionary
    }

    pub fn dictionary_version(&self) -> u64 {
        self.dictionary_version
    }

    fn terms(&self) -> Vec<String> {
        self.dictionary.iter().map(|t| t.term.clone()).collect()
    }

    /// The dictionary of `origin` is now this one: what was found under the old one goes, and the field is checked
    /// again. False when another sign-in is current. The same terms change nothing.
    pub fn set_dictionary(&mut self, origin: &config::Origin, terms: Vec<dictionary::Term>) -> bool {
        if !self.takes(origin) {
            return false;
        }
        let same = terms.len() == self.dictionary.len() && terms.iter().all(|t| self.dictionary.contains(t));
        if !same {
            self.dictionary = terms;
            self.dictionary_version += 1;
            self.cache.clear();
            self.parked.clear();
            let terms = self.terms();
            if let Some(c) = self.current.as_mut() {
                c.field.dictionary(&terms);
                c.rects.clear();
            }
            // Its issue's place in the list may be another's now.
            if self.card.as_ref().is_some_and(|k| k.mode == CardMode::Issue) {
                self.card = None;
            }
        }
        true
    }

    /// A check's answer: kept (cache, the field's issues) only if it belongs to the current sign-in, field and
    /// dictionary (`version`: the one it was asked under).
    fn checked(&mut self, id: u64, origin: &config::Origin, version: u64, t: &str, r: Result<api::CheckResult, String>, typos: Vec<Issue>) -> bool {
        if !self.takes(origin) || version != self.dictionary_version {
            return false;
        }
        match r {
            Ok(mut r) => {
                self.last_check = Some((r.model.clone(), r.took_ms));
                self.last_error = None;
                // The server held the model to the dictionary; the system's spell checker knows nothing of it.
                let terms = self.terms();
                for typo in typos.into_iter().filter(|i| !inmargin_core::dictionary::alters(t, i, &terms)) {
                    if !r.issues.iter().any(|i| typo.start < i.end && typo.end > i.start) {
                        r.issues.push(typo);
                    }
                }
                r.issues.sort_by_key(|i| i.start);
                if self.cache.len() > 200 {
                    self.cache.retain(|_, (at, ..)| at.elapsed() < CACHE_FOR);
                }
                // With a conversation, the answer is for that moment: the same words may answer another one.
                if !r.in_context {
                    self.cache.insert(t.to_string(), (Instant::now(), r.issues.clone(), r.rewrite.clone(), r.tone.clone()));
                }
                if let Some(c) = self.current.as_mut().filter(|c| c.focus.id == id && c.origin.same_sign_in(origin)) {
                    let was = spans(&c.field);
                    c.field.checked(t, r.issues, r.rewrite);
                    if inmargin_core::text::alike(c.field.text(), t) {
                        c.field.tone = r.tone;
                    }
                    self.follow_issues(&was);
                }
            }
            Err(e) => {
                // Refused (the day's quota, a session that ended): asking again doesn't help.
                let again = !e.starts_with('4');
                self.last_error = Some(e);
                if let Some(c) = self.current.as_mut().filter(|c| c.focus.id == id && c.origin.same_sign_in(origin)) {
                    c.field.check_failed(t, Instant::now(), again);
                }
            }
        }
        true
    }

    /// Takes in what was read this tick; returns what was sent and goes to the memory (with its app and language).
    fn observe(&mut self, f: Focus, el: Element, site: Option<String>, origin: &config::Origin, language: Option<String>, now: Instant) -> Vec<(inmargin_core::Sent, String, Option<String>, config::Origin)> {
        let text = f.text.clone().unwrap_or_default();
        let mut out = Vec::new();
        self.idle_reason.clear();
        if let Some(c) = self.current.as_mut().filter(|c| c.focus.id == f.id) {
            let typed = !inmargin_core::text::alike(c.field.text(), &text);
            let (role, lang) = (c.focus.role.clone(), c.language.clone());
            let listed = c.field.issues().len();
            let sent = c.field.update(&text, now);
            // Some are gone: the places known are of others, until they are found again.
            if c.field.issues().len() != listed {
                c.rects.clear();
            }
            if typed && language.is_some() {
                c.language = language;
            }
            c.focus = f.clone();
            c.el = el;
            c.site = site;
            // What a card says is of the text as it was.
            if typed {
                self.card = None;
            }
            if let Some(sent) = sent {
                self.card = None;
                if worth_remembering(self, &sent, &role, now) {
                    if TEXT_FIELDS.contains(&role.as_str()) {
                        self.chats.insert(f.bundle.clone());
                    }
                    out.push((sent, f.bundle.clone(), lang, origin.clone()));
                }
            }
            return out;
        }
        // Some apps put a new element in after sending: the same app, the same place, now empty.
        let replaced = self.current.as_ref().is_some_and(|old| old.focus.pid == f.pid && old.focus.frame == f.frame && text.trim().is_empty());
        if !replaced {
            self.park();
        }
        if let Some(old) = self.current.take() {
            {
                let mut field = old.field;
                if let Some(sent) = field.update("", now) {
                    if worth_remembering(self, &sent, &old.focus.role, now) {
                        out.push((sent, f.bundle.clone(), old.language, old.origin));
                    }
                }
            }
        }
        self.card = None;
        let (wait, _) = config::pause_for(&self.cfg.check);
        let field = self.unpark(f.id, &text, now).unwrap_or_else(|| Field::new(&text, now - wait, wait));
        self.current = Some(Current { language, focus: f, el, site, origin: origin.clone(), field, rects: Vec::new() });
        out
    }
}

/// On Windows the taskbar is in front once its icons are clicked: that isn't an app one writes in.
const SHELL: [&str; 4] = ["explorer.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe", "searchhost.exe"];

/// Keeps which app is in front; asks for its name only when it changes.
fn note_front(state: &Shared, own: i32) {
    let Some(pid) = ax::frontmost_pid().filter(|p| *p != own) else { return };
    if state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).front.as_ref().is_some_and(|f| f.0 == pid) {
        return;
    }
    let bundle = ax::bundle_of(pid);
    if bundle.is_empty() || SHELL.contains(&bundle.to_lowercase().as_str()) {
        return;
    }
    let name = ax::name_of(pid);
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).front = Some((pid, bundle, name));
}

/// The loop itself: never returns, except by a panic. Each tick: the settings, fresh (a pause or an exclusion holds
/// from the next read on), the capture policy, then what was read. The state's lock is never held while asking
/// another app or the network.
fn follow(app: AppHandle, state: Shared) {
    let own = std::process::id() as i32;
    let mut last_flush = Instant::now() - Duration::from_secs(60);
    let mut last_sync: Option<Instant> = None;
    let mut shown_paused: Option<bool> = None;
    let mut spoken: Option<String> = None;
    // The last text read and its language: the language is detected again only when the text changes.
    let mut seen: (u64, String, Option<String>) = (0, String::new(), None);
    loop {
        std::thread::sleep(TICK);
        note_front(&state, own);
        let cfg = config::load();
        if spoken.as_ref() != Some(&cfg.ui_language) {
            crate::relabel(&app);
            spoken = Some(cfg.ui_language.clone());
        }
        if shown_paused != Some(cfg.paused) {
            crate::show_paused(&app, cfg.paused);
            shown_paused = Some(cfg.paused);
        }
        crate::show_account(&cfg);
        // The sign-in this tick reads under: a field is tied to it from the moment it is read.
        let origin = cfg.origin();
        let signed_in = origin.is_some();
        if signed_in && last_flush.elapsed() > Duration::from_secs(20) && api::pending() > 0 {
            last_flush = Instant::now();
            tauri::async_runtime::spawn(async { api::flush().await; });
        }
        let trusted = ax::is_trusted();
        let why = gate(trusted, cfg.paused, signed_in);
        let applying = {
            let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            (s.trusted, s.signed_in, s.paused) = (trusted, signed_in, cfg.paused);
            s.cfg = cfg.clone();
            if s.switch(origin.as_ref()) {
                last_sync = None;
            }
            s.applying
        };
        if !why.is_empty() {
            idle(&app, &state, why);
            continue;
        }
        // A fix being written: the field is half-changed, keep everything as it is.
        if applying {
            hover(&app, &state);
            continue;
        }
        let notice = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).notice.as_ref().map(|n| (n.pid, n.until));
        if notice.is_some_and(|(pid, until)| Instant::now() > until || ax::frontmost_pid().is_some_and(|p| p != pid && p != own)) {
            state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).notice = None;
        }
        let (f, el, site) = match capture(&Ax, &cfg, own) {
            Capture::Own => {
                cover(&app, &state);
                paint(&app, &state);
                hover(&app, &state);
                continue;
            }
            Capture::Idle(why) => {
                // A busy app shows no focused field for a moment: what is drawn stays, or it would blink. Nothing is read.
                let blink = {
                    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    let same = s.current.as_ref().is_some_and(|c| ax::frontmost_pid().is_none_or(|p| p == c.focus.pid));
                    BLINKS.contains(&why.as_str()) && same && s.blank_since.get_or_insert_with(Instant::now).elapsed() < BLINK
                };
                if !blink {
                    idle(&app, &state, &why);
                }
                continue;
            }
            Capture::Read(f, el, site) => (f, el, site),
        };
        let Some(origin) = origin else { continue };
        let now = Instant::now();
        if last_sync.map_or(true, |at| at.elapsed() > dictionary::SYNC_EVERY) {
            last_sync = Some(now);
            tauri::async_runtime::spawn(dictionary::sync(state.clone(), origin.clone()));
        }
        let text = f.text.clone().unwrap_or_default();
        if seen.0 != f.id || seen.1 != text {
            seen = (f.id, text.clone(), language_of(&text));
        }
        let id = f.id;
        let around = cfg.reads_around(&f.bundle);
        let (sent, due) = {
            let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            // A fix started while this was read, or another sign-in: what was read is already old.
            if s.applying || !s.takes(&origin) {
                continue;
            }
            let moved = s.current.as_ref().is_some_and(|c| c.focus.id == f.id && c.focus.frame != f.frame);
            s.blank_since = None;
            s.moving = ax::mouse_down() && (s.moving || moved);
            if s.moving {
                s.card = None;
            }
            let sent = s.observe(f, el, site, &origin, seen.2.clone(), now);
            let asked = s.asked == Some(id);
            let chat = s.current.as_ref().is_some_and(|c| s.chats.contains(&c.focus.bundle));
            let c = s.current.as_mut().unwrap();
            // Checked after a pause, unless only ⌃⌥I asks; then a form's short entry, or numbers, aren't (⌃⌥I still can).
            let (wait, quick) = if asked { (Duration::ZERO, Duration::ZERO) } else { config::pause_for(&cfg.check) };
            c.field.pace(wait, quick);
            let one_line = TEXT_FIELDS.contains(&c.focus.role.as_str()) && !chat;
            let wanted = asked || c.field.retrying() || (cfg.check != "shortcut" && inmargin_core::text::checkable(c.field.text(), one_line));
            let due = if wanted { c.field.due(now) } else { None };
            if due.is_some() && asked {
                s.asked = None;
            }
            // Already checked lately (the same words, here or in another field): the answer again, no call.
            let cached = due.as_ref().filter(|_| !around).and_then(|t| s.cache.get(t).filter(|(at, ..)| at.elapsed() < CACHE_FOR).map(|(_, i, r, tone)| (i.clone(), r.clone(), tone.clone())));
            let version = s.dictionary_version;
            let c = s.current.as_mut().unwrap();
            let due = match (due, cached) {
                (Some(t), Some((issues, rewrite, tone))) => {
                    let was = spans(&c.field);
                    c.field.checked(&t, issues, rewrite);
                    c.field.tone = tone;
                    s.follow_issues(&was);
                    None
                }
                (due, _) => due.map(|t| (t, c.language.clone(), c.focus.bundle.clone(), c.origin.clone(), version, around.then(|| c.el.clone()))),
            };
            (sent, due)
        };
        if !sent.is_empty() {
            for (s, bundle, lang, from) in &sent {
                if let Err(e) = api::remember(s, bundle, lang.as_deref(), from) {
                    // Not kept: say so where the settings and the tests look.
                    eprintln!("outbox: {e}");
                    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).last_error = Some(format!("couldn't keep a sent message: {e}"));
                }
            }
            state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).sent += sent.len();
            last_flush = Instant::now();
            tauri::async_runtime::spawn(async { api::flush().await; });
        }
        if let Some((t, detected, bundle, from, version, around)) = due {
            check(&app, &state, id, from, version, t, detected, bundle, around);
        }
        if cfg.mode == "auto" {
            fix_by_itself(&state, id);
        }
        // Where the open issues are now (the text may have scrolled).
        locate_issues(&state, id);
        cover(&app, &state);
        hover(&app, &state);
        paint(&app, &state);
    }
}

/// Whether one of our own windows is over the field (with the menu bar's panel open, nothing is drawn). They stay above the app being written in when the system doesn't
/// bring this app to the front with them.
fn cover(app: &AppHandle, state: &Shared) {
    let ours = ["settings", "welcome"].iter().filter_map(|l| app.get_webview_window(l)).any(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false));
    let spots = if ours {
        let s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        s.current.as_ref().and_then(|c| c.focus.frame).map(|f| [(f.x + 8.0, f.y + f.h / 2.0), (f.x + f.w / 2.0, f.y + f.h / 2.0), (f.x + f.w - 8.0, f.y + f.h - 8.0)])
    } else {
        None
    };
    let own = std::process::id() as i32;
    let panel = app.get_webview_window("tray").is_some_and(|w| w.is_visible().unwrap_or(false));
    let covered = panel || spots.is_some_and(|p| p.iter().any(|(x, y)| ax::window_owner_at(*x, *y) == Some(own)));
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.covered = covered;
    if covered {
        s.card = None;
    }
}

/// Fixes one plain mistake in field `id` without being asked: only once the text was checked as it is, nothing is
/// selected and no card is open; the caret goes back to where it was. A field that doesn't take it is left alone.
fn fix_by_itself(state: &Shared, id: u64) {
    let (el, (start, end, original, fix), caret) = {
        let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if s.applying || s.moving || s.covered || s.card.is_some() || s.auto_off == Some(id) || ax::mouse_down() || ax::idle() < TICK * 8 {
            return;
        }
        let Some(c) = s.current.as_ref().filter(|c| c.focus.id == id) else { return };
        let Some((caret, _)) = c.focus.selection.filter(|(a, b)| a == b) else { return };
        let Some(edit) = c.field.next_auto(caret).and_then(|n| c.field.fix_of(n)) else { return };
        let job = (c.el.clone(), edit, caret);
        s.applying = true;
        job
    };
    let before = el.text();
    let done = el.replace_quietly(start, end, &original, &fix);
    let len = fix.encode_utf16().count();
    if done.is_err() {
        // The words may have been left selected: the next key would erase them.
        if el.text() == before {
            el.caret_to(caret);
        }
    } else if ax::idle() >= TICK * 8 {
        el.caret_to(if caret >= end { caret - (end - start) + len } else if caret > start { start + len } else { caret });
    }
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.applying = false;
    match done {
        Ok(()) => {
            if let Some(c) = s.current.as_mut().filter(|c| c.focus.id == id) {
                if let Some(n) = c.field.at(start, end, &fix) {
                    c.field.accept_auto(n);
                }
            }
        }
        Err(e) => {
            eprintln!("fix by itself: {e}");
            s.auto_off = Some(id);
        }
    }
}

/// Asks the server to check field `id`'s text `t`, in the background, as the sign-in the field was read under (never
/// another: then it isn't asked). The answer is kept only for that field under that sign-in.
fn check(app: &AppHandle, state: &Shared, id: u64, origin: config::Origin, version: u64, t: String, detected: Option<String>, bundle: String, around: Option<Element>) {
    let (st, app2) = (state.clone(), app.clone());
    tauri::async_runtime::spawn(async move {
        // The conversation above the field, in the apps the person switched on.
        let talk = match around {
            Some(el) => tauri::async_runtime::spawn_blocking(move || el.conversation()).await.ok().flatten(),
            None => None,
        };
        // The spell checker answers at once, in the language the device sees: its typos show while the server reads.
        // (Not for a few words: their language is a guess.)
        let early = detected.clone().filter(|l| l.len() == 2 && inmargin_core::text::words(&t) >= 4);
        let first = early.clone().map(|l| {
            let (app, st, t, origin) = (app2.clone(), st.clone(), t.clone(), origin.clone());
            tauri::async_runtime::spawn_blocking(move || {
                let typos = spelling(&app, &t, &l);
                let shown = st.lock().unwrap_or_else(std::sync::PoisonError::into_inner).typos(id, &origin, version, &t, &typos);
                if shown {
                    locate_issues(&st, id);
                    paint(&app, &st);
                }
                typos
            })
        });
        let r = api::check(&origin, &t, &bundle, detected.as_deref(), talk.as_deref()).await;
        let mut typos = match first {
            Some(first) => first.await.unwrap_or_default(),
            None => Vec::new(),
        };
        // The spell checker's typos the model didn't already cover, in the text's language.
        let lang = r.as_ref().map(|r| r.language.clone()).unwrap_or_default();
        if early.as_ref() != Some(&lang) {
            typos = if r.is_ok() && lang.len() == 2 { spelling(&app2, &t, &lang) } else { Vec::new() };
        }
        let kept = st.lock().unwrap_or_else(std::sync::PoisonError::into_inner).checked(id, &origin, version, &t, r.map_err(|e| e.to_string()), typos);
        if kept {
            // Placed now, so the underlines and the badge's count appear together.
            locate_issues(&st, id);
            paint(&app2, &st);
        }
    });
}

/// Which issue is under the mouse; shows or hides the card for it.
fn hover(app: &AppHandle, state: &Shared) {
    let (mx, my) = ax::mouse();
    let down = ax::mouse_down();
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let clicked = down && !s.mouse_was_down;
    s.mouse_was_down = down;
    let over = s.current.as_ref().filter(|_| !s.moving).and_then(|c| {
        c.rects.iter().find(|(_, rs)| rs.iter().any(|r| seen(c, r) && Rect { x: r.x - 1.0, y: r.y - 2.0, w: r.w + 2.0, h: r.h + 6.0 }.contains(mx, my))).map(|(n, rs)| (*n, rs[0]))
    });
    let on_card = s.card.as_ref().is_some_and(|c| c.rect.contains(mx, my));
    let on_badge = s.badge_rect.is_some_and(|b| b.contains(mx, my));
    if clicked && !on_card && !on_badge {
        // A click on an underline pins its card; anywhere else closes what is open.
        s.card = over.map(|(n, r)| Card::issue(n, r, true));
    } else if let Some(card) = s.card.as_mut() {
        if card.mode != CardMode::Issue {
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
/// Asks for a check of the field now, when its text wasn't checked yet. Whether it did.
pub fn ask(state: &Shared) -> bool {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(c) = s.current.as_mut() else { return false };
    if (c.field.status() != Status::Typing && !c.field.try_again(Instant::now())) || c.field.issues().iter().any(Issue::open) {
        return false;
    }
    s.asked = Some(c.focus.id);
    true
}

pub fn nav(state: &Shared, dir: i32) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(c) = s.current.as_ref() else { return };
    let open = |n: &usize| c.field.issues().get(*n).is_some_and(Issue::open);
    let placed: Vec<(usize, Rect)> = c.rects.iter().filter(|(n, _)| open(n)).filter_map(|(n, rs)| rs.first().map(|r| (*n, *r))).collect();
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

/// Whether an answer may be drafted for this field: the person switched it on, for this app.
pub fn can_reply(s: &State, c: &Current) -> bool {
    s.cfg.reply && s.cfg.reads_around(&c.focus.bundle) && c.focus.role == "AXTextArea"
}

pub fn card_view(s: &State) -> Option<CardView> {
    let card = s.card.as_ref()?;
    let c = s.current.as_ref()?;
    let issues = visible_issues(&c.field);
    let issue = card.issue.and_then(|n| c.field.marked().find(|(k, _)| *k == n)).map(|(n, i)| (n, i.clone()));
    if card.mode == CardMode::Issue && issue.is_none() {
        return None;
    }
    let position = (card.issue.and_then(|n| issues.iter().position(|(k, _)| *k == n)).map_or(0, |p| p + 1), issues.len());
    let terms = issues.iter().filter_map(|(n, i)| Some((*n, inmargin_core::dictionary::term_of(i)?))).collect();
    Some(CardView {
        mode: card.mode, issue, position, issues, terms, rewrite: c.field.rewrite.clone(),
        tone: c.field.tone.clone(), hint: s.cfg.mode == "hint", can_reply: can_reply(s, c), status: c.field.status(), app: c.focus.bundle.clone(),
        app_name: ax::name_of(c.focus.pid), site: c.site.clone(),
        site_name: c.site.as_deref().map(inmargin_core::site::shown), pinned: card.pinned, refused: card.refused, text: c.field.text().to_string(), target: target(c),
    })
}

fn show_card(app: &AppHandle, state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let card = card_view(&s).map(|v| serde_json::json!(v)).zip(s.card.as_ref().map(|c| c.rect));
    let shown = card.or_else(|| s.notice.as_ref().map(|n| (serde_json::json!(n), n.rect)));
    let key = serde_json::to_string(&shown.as_ref().map(|(v, r)| (v, r.x as i64, r.y as i64))).unwrap_or_default();
    if key == s.carded {
        return;
    }
    s.carded = key;
    drop(s);
    let Some(w) = app.get_webview_window("card") else { return };
    match shown {
        Some((v, r)) => {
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
            conceal(&w);
        }
    }
}

/// The card's height, as its page measured it: placed again, since it may now flip above.
pub fn card_height(app: &AppHandle, state: &Shared, h: f64) {
    let rect = {
        let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(c) = s.card.as_mut() {
            c.rect = fit(c.mode, c.anchor, h);
            Some(c.rect)
        } else {
            s.notice.as_mut().map(|n| {
                n.rect = fit(CardMode::Panel, n.anchor, h);
                n.rect
            })
        }
    };
    if let (Some(r), Some(w)) = (rect, app.get_webview_window("card")) {
        place(&w, r);
    }
}

/// Whether words at `r` can be seen: their line isn't scrolled out of the field.
fn seen(c: &Current, r: &Rect) -> bool {
    c.focus.frame.is_some_and(|f| f.contains(r.x + r.w / 2.0, r.y + r.h / 2.0))
}

pub fn paint_now(s: &State) -> Paint {
    let Some(c) = s.current.as_ref() else {
        return Paint { visible: false, frame: Rect::default(), status: Status::Idle, open: 0, soft: false, marks: Vec::new(), rewrite: false, corner: Corner::Nothing };
    };
    let hovered = s.card.as_ref().filter(|k| k.mode == CardMode::Issue).and_then(|k| k.issue);
    let marks = c
        .rects
        .iter()
        .map(|(n, rs)| (n, rs.iter().copied().filter(|r| seen(c, r)).collect::<Vec<_>>()))
        .filter(|(_, rs)| !rs.is_empty())
        .filter_map(|(n, rs)| {
            let i = c.field.issues().get(*n)?;
            Some(Mark { n: *n, severity: i.severity.clone(), category: i.category.clone(), rects: rs, hovered: hovered == Some(*n), auto: i.auto })
        })
        .collect();
    Paint {
        visible: c.focus.frame.is_some() && !s.moving && !s.covered,
        frame: c.focus.frame.unwrap_or_default(),
        status: c.field.status(),
        // Every open issue counts, drawn or not: an app may not say where some words are, they are still there.
        open: c.field.open_issues().count(),
        soft: c.field.open_issues().all(|(_, i)| i.severity == "suggestion"),
        marks,
        rewrite: c.field.rewrite.is_some(),
        corner: corner(s, c),
    }
}

/// What the field's corner shows. Margo only when there is something to say: she isn't there while one just writes.
fn corner(s: &State, c: &Current) -> Corner {
    let mut open = c.field.open_issues().map(|(_, i)| i).peekable();
    if c.field.text().trim().is_empty() {
        return if can_reply(s, c) { Corner::Reply } else { Corner::Nothing };
    }
    let status = c.field.status();
    if status == Status::Failed {
        return Corner::Failed;
    }
    if s.cfg.margo {
        return if open.peek().is_some() {
            if open.any(|i| i.category == "tone") { Corner::Worry } else { Corner::Found }
        } else if s.smile.is_some_and(|t| t.elapsed() < SMILE) {
            Corner::Good
        } else {
            Corner::Nothing
        };
    }
    match status {
        Status::Checking => Corner::Checking,
        _ if open.peek().is_some() => Corner::Count,
        Status::Checked => Corner::Ok,
        _ => Corner::Nothing,
    }
}

impl State {
    /// Nothing left to fix where there was something: a moment to be glad.
    fn mood(&mut self) {
        let Some(c) = self.current.as_ref() else {
            (self.had_open, self.smile) = (None, None);
            return;
        };
        let id = c.focus.id;
        if c.field.open_issues().next().is_some() {
            (self.had_open, self.smile) = (Some(id), None);
        } else if self.had_open != Some(id) {
            (self.had_open, self.smile) = (None, None);
        } else if self.smile.is_none() && c.field.status() == Status::Checked {
            self.smile = Some(Instant::now());
        } else if self.smile.is_some_and(|t| t.elapsed() >= SMILE) {
            (self.had_open, self.smile) = (None, None);
        }
    }
}

/// Where the corner's window goes. Margo stands on the field's lower edge, never taller than it.
fn corner_rect(f: Rect, corner: Corner, pill: Option<f64>) -> Option<Rect> {
    let at = |w: f64, h: f64, up: f64| Rect { x: f.x + f.w - w - 4.0, y: f.y + f.h - h - up, w, h };
    match corner {
        Corner::Nothing => None,
        Corner::Found | Corner::Worry | Corner::Good => Some(at(34.0, f.h.clamp(22.0, 56.0), 0.0)),
        Corner::Reply => Some(at(pill.unwrap_or(150.0).min((f.w - 8.0).max(60.0)), 28.0, if f.h < 44.0 { (f.h - 28.0) / 2.0 } else { 6.0 })),
        _ => Some(at(34.0, 22.0, 4.0)),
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
            // Drawn around what the page painted last: asked again, since the page may have changed shape.
            let _: () = msg_send![ns as *mut AnyObject, invalidateShadow];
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

/// Hides one of our floating windows, as `reveal` showed it.
pub fn conceal(w: &tauri::WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        ax::hide(h.0 as isize);
    }
    #[cfg(not(windows))]
    let _ = w.hide();
}

pub fn paint(app: &AppHandle, state: &Shared) {
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    s.mood();
    let p = paint_now(&s);
    let pill = s.pill;
    let key = serde_json::to_string(&(&p, pill.map(|w| w as i64))).unwrap_or_default();
    if key == s.painted {
        return;
    }
    s.painted = key;
    drop(s);
    let (overlay, badge) = (app.get_webview_window("overlay"), app.get_webview_window("badge"));
    if !p.visible {
        state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).badge_rect = None;
        if let Some(w) = overlay {
            conceal(&w);
        }
        if let Some(w) = badge {
            conceal(&w);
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
        let r = corner_rect(f, p.corner, pill);
        state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).badge_rect = r;
        let _ = app.emit_to("badge", "paint", &p);
        match r {
            Some(r) => {
                place(&w, r);
                reveal(&w);
            }
            None => conceal(&w),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A focused field as a test sets it up; counts what the engine asks.
    struct Fake {
        pid: i32,
        bundle: &'static str,
        secure: ax::Secure,
        is_text: bool,
        page: ax::Page,
        fields: Cell<usize>,
        pages: Cell<usize>,
        reads: Cell<usize>,
    }

    impl Fake {
        fn new(bundle: &'static str) -> Fake {
            Fake { pid: 42, bundle, secure: ax::Secure::No, is_text: true, page: ax::Page::NotWeb, fields: Cell::new(0), pages: Cell::new(0), reads: Cell::new(0) }
        }
    }

    impl Source for Fake {
        type El = ();
        fn front(&self) -> Option<i32> {
            Some(self.pid)
        }
        fn bundle(&self, _: i32) -> String {
            self.bundle.into()
        }
        fn field(&self, pid: i32) -> Option<(ax::Field, ())> {
            self.fields.set(self.fields.get() + 1);
            let role = if self.is_text { "AXTextArea" } else { "AXButton" };
            Some((ax::Field { pid, bundle: self.bundle.into(), role: role.into(), is_text: self.is_text, secure: self.secure, frame: None, id: 7 }, ()))
        }
        fn page(&self, _: &ax::Field, _: &()) -> ax::Page {
            self.pages.set(self.pages.get() + 1);
            self.page.clone()
        }
        fn read(&self, f: &ax::Field, _: &()) -> Focus {
            self.reads.set(self.reads.get() + 1);
            Focus { pid: f.pid, bundle: f.bundle.clone(), role: f.role.clone(), secure: false, text: Some("hello there".into()), selection: Some((0, 0)), frame: None, id: f.id }
        }
    }

    fn cfg() -> config::Config {
        config::Config { excluded: vec!["com.1password.1password".into()], ..config::Config::default() }
    }

    #[test]
    fn an_allowed_text_field_is_read() {
        let f = Fake::new("com.apple.TextEdit");
        assert!(matches!(capture(&f, &cfg(), 1), Capture::Read(ref x, (), _) if x.text.as_deref() == Some("hello there")));
        assert_eq!(f.reads.get(), 1);
    }

    #[test]
    fn an_excluded_app_isnt_even_asked_for_its_field() {
        let f = Fake::new("com.1password.1password");
        assert!(matches!(capture(&f, &cfg(), 1), Capture::Idle(ref w) if w.contains("excluded")));
        assert_eq!((f.fields.get(), f.reads.get()), (0, 0));
    }

    #[test]
    fn paused_reads_nothing() {
        let f = Fake::new("com.apple.TextEdit");
        let c = config::Config { paused: true, ..cfg() };
        assert!(matches!(capture(&f, &c, 1), Capture::Idle(_)));
        assert_eq!((f.fields.get(), f.reads.get()), (0, 0));
    }

    #[test]
    fn a_password_field_or_one_that_cant_be_told_apart_isnt_read() {
        for secure in [ax::Secure::Yes, ax::Secure::Unknown] {
            let f = Fake { secure, ..Fake::new("com.apple.Safari") };
            assert!(matches!(capture(&f, &cfg(), 1), Capture::Idle(_)));
            assert_eq!(f.reads.get(), 0, "{secure:?}");
        }
    }

    #[test]
    fn our_own_windows_and_other_elements_arent_read() {
        let f = Fake::new("com.apple.TextEdit");
        assert!(matches!(capture(&f, &cfg(), 42), Capture::Own));
        assert_eq!((f.fields.get(), f.reads.get()), (0, 0));
        let f = Fake { is_text: false, ..Fake::new("com.apple.TextEdit") };
        assert!(matches!(capture(&f, &cfg(), 1), Capture::Idle(ref w) if w.contains("not a text field")));
        assert_eq!(f.reads.get(), 0);
    }

    fn on(page: &str) -> Fake {
        Fake { page: ax::Page::Url(page.into()), ..Fake::new("com.google.Chrome") }
    }

    #[test]
    fn an_excluded_site_isnt_read_and_the_others_in_that_browser_are() {
        let c = config::Config { excluded_sites: vec!["google.com".into()], ..cfg() };
        let f = on("https://docs.google.com/document/d/1/edit");
        assert!(matches!(capture(&f, &c, 1), Capture::Idle(ref w) if w.contains("site is excluded (google.com)")));
        assert_eq!(f.reads.get(), 0);
        let f = on("https://www.linkedin.com/feed/");
        assert!(matches!(capture(&f, &c, 1), Capture::Read(_, (), Some(ref s)) if s == "linkedin.com"));
        // The browser's own fields (its address bar) aren't on a site.
        let f = Fake::new("com.google.Chrome");
        assert!(matches!(capture(&f, &c, 1), Capture::Read(_, (), None)));
    }

    #[test]
    fn our_own_web_app_isnt_read() {
        let c = config::Config { auth_url: "https://auth.inmargin.dev".into(), ..cfg() };
        let f = on("https://app.inmargin.dev/");
        assert!(matches!(capture(&f, &c, 1), Capture::Idle(ref w) if w.contains("own web app")));
        assert_eq!(f.reads.get(), 0);
        assert!(matches!(capture(&on("https://inmargin.dev/"), &c, 1), Capture::Read(..)), "the site isn't the app");
    }

    #[test]
    fn a_page_without_an_address_isnt_read_while_sites_are_excluded() {
        let f = Fake { page: ax::Page::Unknown, ..Fake::new("com.apple.Safari") };
        assert!(matches!(capture(&f, &cfg(), 1), Capture::Read(..)), "no site excluded: as before");
        let c = config::Config { excluded_sites: vec!["x.com".into()], ..cfg() };
        assert!(matches!(capture(&f, &c, 1), Capture::Idle(ref w) if w.contains("which site")));
        assert_eq!(f.reads.get(), 1);
    }

    #[test]
    fn only_browsers_are_asked_for_their_page() {
        let f = Fake { page: ax::Page::Url("https://app.slack.com/".into()), ..Fake::new("com.tinyspeck.slackmacgap") };
        let c = config::Config { excluded_sites: vec!["slack.com".into()], ..cfg() };
        assert!(matches!(capture(&f, &c, 1), Capture::Read(_, (), None)));
        assert_eq!(f.pages.get(), 0);
    }

    fn origin(session: &str, who: &str) -> config::Origin {
        config::Origin { auth_url: "a".into(), api_url: "b".into(), session: session.into(),
            account: Some(config::Account { subject: who.into(), workspace: format!("ws-{who}") }) }
    }

    fn answer() -> Result<api::CheckResult, String> {
        Ok(api::CheckResult { language: "en".into(), issues: Vec::new(), rewrite: None, tone: None, model: "m".into(), took_ms: 1, in_context: false })
    }

    #[test]
    fn switching_sign_in_drops_everything_read_under_the_old_one() {
        let (ana, bia) = (origin("s1", "ana"), origin("s2", "bia"));
        let mut s = State::default();
        assert!(s.switch(Some(&ana)));
        assert!(s.checked(7, &ana, s.dictionary_version, "hello there", answer(), Vec::new()));
        s.recent.push((1, Instant::now()));
        assert!(!s.switch(Some(&ana)), "the same sign-in, nothing changes");
        assert_eq!(s.cache.len(), 1);
        assert!(s.switch(Some(&bia)));
        assert!(s.cache.is_empty() && s.recent.is_empty() && s.current.is_none() && s.last_check.is_none());
    }

    #[test]
    fn a_late_answer_from_the_old_sign_in_changes_nothing() {
        let (ana, bia) = (origin("s1", "ana"), origin("s2", "bia"));
        let mut s = State::default();
        s.switch(Some(&bia));
        assert!(!s.checked(7, &ana, s.dictionary_version, "hello there", answer(), Vec::new()));
        assert!(!s.checked(7, &ana, s.dictionary_version, "hello there", Err("x".into()), Vec::new()));
        assert!(s.cache.is_empty() && s.last_check.is_none() && s.last_error.is_none());
        // Ana signed in again is another sign-in too: her old session's answer stays out.
        s.switch(Some(&origin("s3", "ana")));
        assert!(!s.checked(7, &ana, s.dictionary_version, "hello there", answer(), Vec::new()));
    }

    #[test]
    fn the_spell_checker_respects_the_dictionary() {
        let ana = origin("s1", "ana");
        let mut s = State::default();
        s.switch(Some(&ana));
        let text = "the fechoo is redy";
        let typo = |word: &str, fix: &str| {
            let start = text.find(word).unwrap();
            Issue { start, end: start + word.len(), original: word.into(), fix: fix.into(), category: "spelling".into(), severity: "error".into(),
                hint: "h".into(), explanation: "e".into(), action: inmargin_core::Action::None, auto: false, guess: true }
        };
        let typos = || vec![typo("fechoo", "echo"), typo("redy", "ready")];
        let found = |s: &State| s.cache[text].1.iter().map(|i| i.original.clone()).collect::<Vec<_>>();
        let before = s.dictionary_version;
        assert!(s.checked(7, &ana, before, text, answer(), typos()));
        assert_eq!(found(&s), ["fechoo", "redy"]);
        let term = dictionary::Term { id: "1".into(), term: "Fechoo".into() };
        assert!(s.set_dictionary(&ana, vec![term.clone()]));
        assert!(s.cache.is_empty(), "what was found under the old one");
        assert!(!s.checked(7, &ana, before, text, answer(), typos()), "asked under the old one");
        let now = s.dictionary_version;
        assert!(s.checked(7, &ana, now, text, answer(), typos()));
        assert_eq!(found(&s), ["redy"]);
        assert!(s.set_dictionary(&ana, vec![term]) && s.dictionary_version == now, "the same terms change nothing");
        assert!(!s.set_dictionary(&origin("s2", "bia"), Vec::new()), "another sign-in's");
        s.set_dictionary(&ana, Vec::new());
        assert!(s.checked(7, &ana, s.dictionary_version, text, answer(), typos()));
        assert_eq!(found(&s), ["fechoo", "redy"], "removed, marked again");
    }

    #[test]
    fn the_corner_fits_the_field() {
        let field = |h: f64| Rect { x: 100.0, y: 500.0, w: 400.0, h };
        for c in [Corner::Found, Corner::Worry, Corner::Good] {
            let r = corner_rect(field(120.0), c, None).unwrap();
            assert_eq!((r.x + r.w, r.y + r.h, r.h), (496.0, 620.0, 56.0), "on the lower edge");
            assert_eq!(corner_rect(field(30.0), c, None).unwrap().y, 500.0, "never above a one-line field");
        }
        assert_eq!(corner_rect(field(40.0), Corner::Reply, Some(133.0)).unwrap(), Rect { x: 363.0, y: 506.0, w: 133.0, h: 28.0 });
        assert!(corner_rect(field(40.0), Corner::Nothing, None).is_none());
    }

    fn sent(text: &str) -> inmargin_core::Sent {
        inmargin_core::Sent { text: text.into(), issues: None }
    }

    #[test]
    fn what_is_remembered() {
        let now = Instant::now();
        let mut recent = Vec::new();
        assert!(remembered(&mut recent, &sent("see you at three then"), "AXTextArea", true, false, now));
        assert!(!remembered(&mut recent, &sent("see you at three then"), "AXTextArea", true, false, now), "the same text twice");
        assert!(!remembered(&mut recent, &sent("a cleared draft here"), "AXTextArea", false, false, now), "cleared, not sent");
        assert!(!remembered(&mut recent, &sent("ok"), "AXTextArea", true, true, now), "too short");
        assert!(!remembered(&mut recent, &sent("weather in lisbon today"), "AXTextField", true, false, now), "a search box");
        assert!(remembered(&mut recent, &sent("im in see you at 3"), "AXTextField", true, true, now), "a one-line chat box, after Return");
    }
}
