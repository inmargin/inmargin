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
}

/// What is known of the focused element.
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

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(any(target_os = "macos", windows)))]
mod other {
    use super::*;
    pub fn is_trusted() -> bool { false }
    pub fn prompt_trust() {}
    pub fn focus() -> Option<(Focus, Element)> { None }
    pub fn mouse() -> (f64, f64) { (0.0, 0.0) }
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
        pub fn text(&self) -> Option<String> { None }
        pub fn describe(&self) -> (Vec<String>, Vec<String>) { (Vec::new(), Vec::new()) }
        pub fn tree(&self, _depth: usize) -> serde_json::Value { serde_json::Value::Null }
        pub fn runs_info(&self) -> Vec<(usize, usize, Option<[f64; 4]>)> { Vec::new() }
        pub fn probe(&self, _s: usize, _e: usize) -> serde_json::Value { serde_json::Value::Null }
        pub fn index_at(&self, _x: f64, _y: f64) -> Option<usize> { None }
        pub fn caret_rect(&self) -> Option<Rect> { None }
        pub fn bounds(&self, _start: usize, _end: usize) -> Vec<Rect> { Vec::new() }
        pub fn replace(&self, _start: usize, _end: usize, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn set_text(&self, _text: &str) -> Result<(), String> { Err("not a Mac".into()) }
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
pub use other::*;
