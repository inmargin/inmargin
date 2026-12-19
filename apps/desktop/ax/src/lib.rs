//! The focused text field of whatever app is in front, read and written through the macOS Accessibility API
//! (mac.rs) or Windows UI Automation (win.rs).
//! Everything is a plain value; an app that is busy or doesn't expose its text yields None, never a crash.
//! Offsets are UTF-16 code units (CFRange), as the API counts them. Coordinates are screen points, origin at the top
//! left of the main display, y down (the Accessibility API's own).
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }

    /// The part of it inside `o`; None when there is none.
    pub fn within(&self, o: &Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = ((self.x + self.w).min(o.x + o.w) - x, (self.y + self.h).min(o.y + o.h) - y);
        (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
    }
}

/// What rich editors call themselves, or their only paragraph, while empty and showing a placeholder: ProseMirror as
/// ChatGPT and Codex use it, Tiptap, Quill.
#[allow(dead_code)]
pub(crate) const EMPTY_CLASSES: [&str; 4] = ["placeholder", "is-editor-empty", "is-empty", "ql-blank"];

/// Whether a field is a password field. `Unknown` when asking failed (a busy app, a timeout): treated as one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Secure {
    No,
    Yes,
    Unknown,
}

/// The focused element as identified, before anything in it is read: enough to decide whether it may be.
#[derive(Debug, Clone, Serialize)]
pub struct Field {
    pub pid: i32,
    pub bundle: String,
    pub role: String,
    /// A text field that exposes its text (its value is what `Element::read` reads).
    pub is_text: bool,
    pub secure: Secure,
    pub frame: Option<Rect>,
    /// Identifies the element while it lives: a new id is a new field.
    pub id: u64,
}

/// The page a field is on, as a browser tells it (`Element::page`), asked before the field's value is read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Page {
    /// Not in a web page: a native field, or the browser's own (its address bar).
    NotWeb,
    /// In a web page, at this address (the top page's, not a frame's).
    Url(String),
    /// In a web page whose address couldn't be had.
    Unknown,
}

/// What is known of the focused element, once read.
#[derive(Debug, Clone, Serialize)]
pub struct Focus {
    pub pid: i32,
    pub bundle: String,
    pub role: String,
    /// A password field: never read.
    pub secure: bool,
    /// Its text, when it is a text field that exposes it.
    pub text: Option<String>,
    /// Caret or selection, in UTF-16 units.
    pub selection: Option<(usize, usize)>,
    pub frame: Option<Rect>,
    /// Identifies the element while it lives (its CFHash and pid): a new id is a new field.
    pub id: u64,
}

/// An app, as a list shows it.
#[derive(Debug, Clone)]
pub struct App {
    /// What `Field::bundle` says for it: a bundle id on a Mac, an executable on Windows ("slack.exe").
    pub id: String,
    pub name: String,
    /// A PNG.
    pub icon: Option<Vec<u8>>,
}

#[allow(dead_code)]
pub(crate) fn by_name(mut apps: Vec<App>) -> Vec<App> {
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

/// Tests only: how long a write waits between selecting the words and writing them, so a test can change the field
/// in between (the dev build's test door sets it). 0 in use.
static WRITE_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn set_write_delay(ms: u64) {
    WRITE_DELAY_MS.store(ms, std::sync::atomic::Ordering::Relaxed);
}

#[allow(dead_code)]
fn write_delay() {
    let ms = WRITE_DELAY_MS.load(std::sync::atomic::Ordering::Relaxed);
    if ms > 0 {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Text as two APIs may each tell it, made comparable: line breaks as one `\n`, typographic quotes as plain ones.
pub fn loose(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").replace(['‘', '’'], "'").replace(['“', '”'], "\"")
}

/// Where the words to replace are in the field's text now (UTF-16 offsets): `[start, end)` if they are still there,
/// else the place they are found nearest to it (the text moved: something was typed before them). None when they are
/// gone: then nothing is written.
pub fn relocate(live: &str, start: usize, end: usize, original: &str) -> Option<(usize, usize)> {
    let units: Vec<u16> = live.encode_utf16().collect();
    let want: Vec<u16> = original.encode_utf16().collect();
    let holds = |a: usize| a + want.len() <= units.len() && units[a..a + want.len()] == want[..];
    if end == start + want.len() && holds(start) {
        return Some((start, end));
    }
    if want.is_empty() {
        return None;
    }
    (0..=units.len().saturating_sub(want.len())).filter(|&a| holds(a)).min_by_key(|&a| a.abs_diff(start)).map(|a| (a, a + want.len()))
}

/// Shifts to try, nearest first, when an app selects by other offsets than its text has (Chromium counts a line or a
/// block break differently in its selection): 0, -1, 1, -2, 2… up to the breaks before `start`, plus one.
pub fn shifts(live: &str, start: usize) -> Vec<isize> {
    let before: String = String::from_utf16_lossy(&live.encode_utf16().take(start).collect::<Vec<_>>());
    let n = before.matches('\n').count() as isize + before.matches('\r').count() as isize + 1;
    let mut out = vec![0];
    for d in 1..=n {
        out.push(-d);
        out.push(d);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_where_they_are_now() {
        assert_eq!(relocate("I is here", 0, 4, "I is"), Some((0, 4)));
        // Something typed before them: they moved.
        assert_eq!(relocate("Hi, I is here", 0, 4, "I is"), Some((4, 8)));
        // Twice in the text: the one nearest to where they were.
        assert_eq!(relocate("I is. And I is.", 9, 13, "I is"), Some((10, 14)));
        assert_eq!(relocate("I am here", 0, 4, "I is"), None, "gone: nothing is written");
        // UTF-16: after an emoji.
        assert_eq!(relocate("😀 I is", 3, 7, "I is"), Some((3, 7)));
    }

    #[test]
    fn shifts_grow_with_the_line_breaks_before() {
        assert_eq!(shifts("one line", 4), vec![0, -1, 1]);
        assert_eq!(shifts("a\nb\nc", 4), vec![0, -1, 1, -2, 2, -3, 3]);
        assert_eq!(loose("it’s\r\nok"), "it's\nok");
    }
}

/// A piece of text and where it is on screen.
#[allow(dead_code)]
pub(crate) struct Line {
    pub x: f64,
    pub y: f64,
    pub text: String,
}

/// Pieces found in any order, as they read: top to bottom, what shares a line joined. The last `chars` of it.
#[allow(dead_code)]
pub(crate) fn lines(mut found: Vec<Line>, chars: usize) -> Option<String> {
    found.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<Line>> = Vec::new();
    for l in found {
        match rows.last_mut() {
            Some(r) if (l.y - r[0].y).abs() < 5.0 => r.push(l),
            _ => rows.push(vec![l]),
        }
    }
    let mut out = Vec::new();
    for mut r in rows {
        r.sort_by(|a, b| a.x.total_cmp(&b.x));
        out.push(r.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" "));
    }
    let all = out.join("\n");
    let skip = all.chars().count().saturating_sub(chars);
    let last: String = all.chars().skip(skip).collect();
    (!last.trim().is_empty()).then(|| last.trim().to_string())
}

#[cfg(test)]
mod conversation {
    use super::{lines, Line};

    #[test]
    fn reads_top_to_bottom_and_keeps_the_newest() {
        let l = |x: f64, y: f64, text: &str| Line { x, y, text: text.into() };
        let found = || vec![l(60.0, 300.0, "Can you send it by Wednesday?"), l(120.0, 281.0, "14:02"), l(60.0, 280.0, "Ana "), l(60.0, 200.0, "Older")];
        assert_eq!(lines(found(), 500).unwrap(), "Older\nAna 14:02\nCan you send it by Wednesday?");
        assert_eq!(lines(found(), 10).unwrap(), "Wednesday?");
        assert!(lines(vec![l(0.0, 0.0, "  ")], 10).is_none());
    }
}

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "macos")]
mod apps_mac;
#[cfg(target_os = "macos")]
pub use apps_mac::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(windows)]
mod apps_win;
#[cfg(windows)]
pub use apps_win::*;

#[cfg(not(any(target_os = "macos", windows)))]
mod other {
    use super::*;
    pub fn is_trusted() -> bool { false }
    pub fn languages() -> Vec<String> { Vec::new() }
    pub fn prompt_trust() {}
    pub fn field(_pid: i32) -> Option<(Field, Element)> { None }
    pub fn mouse() -> (f64, f64) { (0.0, 0.0) }
    pub fn idle() -> std::time::Duration { std::time::Duration::ZERO }
    pub fn window_owner_at(_x: f64, _y: f64) -> Option<i32> { None }
    pub fn bundle_of(_pid: i32) -> String { String::new() }
    pub fn frontmost_pid() -> Option<i32> { None }
    pub fn activate(_pid: i32) {}
    #[derive(Clone, Copy)]
    pub enum Target { Focused, Pid(i32) }
    pub fn type_text(_text: &str, _delay: std::time::Duration, _to: Target) {}
    pub fn key(_code: u16, _flags: u64, _to: Target) {}
    pub fn pid_of(_bundle: &str) -> Option<i32> { None }
    pub fn can_post() -> bool { false }
    pub fn screens() -> Vec<Rect> { Vec::new() }
    pub fn mouse_down() -> bool { false }
    pub fn button_at(_x: f64, _y: f64) -> bool { false }
    pub fn roles_at(_x: f64, _y: f64) -> Vec<String> { Vec::new() }
    pub fn key_down(_code: u16) -> bool { false }
    pub fn name_of(_pid: i32) -> String { String::new() }
    pub fn find_apps(ids: &[String]) -> Vec<Option<App>> { vec![None; ids.len()] }
    pub fn apps() -> Vec<App> { Vec::new() }
    pub fn language(_text: &str) -> Option<String> { None }
    pub struct Misspelling { pub start: usize, pub end: usize, pub word: String, pub guess: String }
    pub fn misspellings(_text: &str, _lang: &str) -> Vec<Misspelling> { Vec::new() }
    pub fn request_post() -> bool { false }
    pub fn bring_to_front(_bundle: &str) -> bool { false }
    pub fn bring_pid_to_front(_pid: i32) -> bool { false }
    pub fn frontmost_bundle() -> Option<String> { None }
    #[derive(Clone)]
    pub struct Element;
    impl Element {
        pub fn read(&self, f: &Field) -> Focus {
            Focus { pid: f.pid, bundle: f.bundle.clone(), role: f.role.clone(), secure: false, text: None, selection: None, frame: f.frame, id: f.id }
        }
        pub fn text(&self) -> Option<String> { None }
        pub fn page(&self) -> Page { Page::NotWeb }
        pub fn describe(&self) -> (Vec<String>, Vec<String>) { (Vec::new(), Vec::new()) }
        pub fn tree(&self, _depth: usize) -> serde_json::Value { serde_json::Value::Null }
        pub fn runs_info(&self) -> Vec<(usize, usize, Option<[f64; 4]>)> { Vec::new() }
        pub fn probe(&self, _s: usize, _e: usize) -> serde_json::Value { serde_json::Value::Null }
        pub fn index_at(&self, _x: f64, _y: f64) -> Option<usize> { None }
        pub fn caret_rect(&self) -> Option<Rect> { None }
        pub fn caret_to(&self, _at: usize) {}
        pub fn conversation(&self) -> Option<String> { None }
        pub fn bounds(&self, _start: usize, _end: usize) -> Vec<Rect> { Vec::new() }
        pub fn replace(&self, _start: usize, _end: usize, _original: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn replace_quietly(&self, _start: usize, _end: usize, _original: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn replace_all(&self, _current: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn set_text(&self, _text: &str) -> Result<(), String> { Err("not a Mac".into()) }
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
pub use other::*;
