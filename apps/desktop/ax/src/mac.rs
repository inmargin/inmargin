// Plain Core Foundation / Accessibility calls with their status codes. Every element read has a short messaging
// timeout, so a hung app costs at most that, once.
use crate::{Field, Focus, Page, Rect, Secure};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;

type Ref = *const c_void;
const UTF8: u32 = 0x0800_0100;
const AX_POINT: u32 = 1;
const AX_SIZE: u32 = 2;
const AX_RECT: u32 = 3;
const AX_RANGE: u32 = 4;

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGPoint { x: f64, y: f64 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGSize { w: f64, h: f64 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CGRect { origin: CGPoint, size: CGSize }
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct CFRange { location: isize, length: isize }

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: Ref) -> bool;
    fn AXUIElementCreateSystemWide() -> Ref;
    fn AXUIElementCopyElementAtPosition(application: Ref, x: f32, y: f32, element: *mut Ref) -> i32;
    fn AXUIElementCreateApplication(pid: i32) -> Ref;
    fn AXUIElementCopyAttributeValue(element: Ref, attribute: Ref, value: *mut Ref) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: Ref, attribute: Ref, parameter: Ref, value: *mut Ref) -> i32;
    fn AXUIElementSetAttributeValue(element: Ref, attribute: Ref, value: Ref) -> i32;
    fn AXUIElementSetMessagingTimeout(element: Ref, seconds: f32) -> i32;
    fn AXUIElementGetPid(element: Ref, pid: *mut i32) -> i32;
    fn AXUIElementCopyAttributeNames(element: Ref, names: *mut Ref) -> i32;
    fn AXUIElementCopyParameterizedAttributeNames(element: Ref, names: *mut Ref) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> Ref;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetType(value: Ref) -> u32;
    fn AXValueGetValue(value: Ref, kind: u32, out: *mut c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: Ref) -> Ref;
    fn CGEventGetLocation(event: Ref) -> CGPoint;
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventPost(tap: u32, event: Ref);
    fn CGEventKeyboardSetUnicodeString(event: Ref, len: usize, chars: *const u16);
    fn CGEventPostToPid(pid: i32, event: Ref);
    fn CGPreflightPostEventAccess() -> bool;
    fn CGGetActiveDisplayList(max: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGEventSourceButtonState(source: i32, button: u32) -> bool;
    fn CGEventSourceKeyState(source: i32, key: u16) -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGEventSourceSecondsSinceLastEventType(source: i32, kind: u32) -> f64;
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> Ref;
    fn CGRectMakeWithDictionaryRepresentation(dict: Ref, rect: *mut CGRect) -> bool;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateWithName(name: Ref, size: f64, matrix: *const c_void) -> Ref;
    fn CTLineCreateWithAttributedString(s: Ref) -> Ref;
    fn CTLineGetTypographicBounds(line: Ref, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
    static kCTFontAttributeName: Ref;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: Ref;
    static kCFBooleanFalse: Ref;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeArrayCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(cf: Ref);
    fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    fn CFNumberGetValue(n: Ref, kind: isize, out: *mut c_void) -> bool;
    fn CFAttributedStringCreate(alloc: Ref, s: Ref, attributes: Ref) -> Ref;
    fn CFNumberCreate(alloc: Ref, kind: isize, value: *const c_void) -> Ref;
    fn CFArrayCreate(alloc: Ref, values: *const Ref, count: isize, callbacks: *const c_void) -> Ref;
    fn CFArrayGetCount(array: Ref) -> isize;
    fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    fn CFRetain(cf: Ref) -> Ref;
    fn CFHash(cf: Ref) -> usize;
    fn CFEqual(a: Ref, b: Ref) -> u8;
    fn CFGetTypeID(cf: Ref) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFURLGetTypeID() -> usize;
    fn CFURLGetString(url: Ref) -> Ref;
    fn CFDictionaryCreate(alloc: Ref, keys: *const Ref, values: *const Ref, n: isize, kcb: *const c_void, vcb: *const c_void) -> Ref;
    fn CFStringCreateWithBytes(alloc: Ref, bytes: *const u8, len: isize, encoding: u32, external: u8) -> Ref;
    fn CFStringGetLength(s: Ref) -> isize;
    fn CFStringGetMaximumSizeForEncoding(len: isize, encoding: u32) -> isize;
    fn CFStringGetCString(s: Ref, buf: *mut c_char, size: isize, encoding: u32) -> u8;
}

/// An owned CF reference.
struct Cf(Ref);

impl Drop for Cf {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}

impl Clone for Cf {
    fn clone(&self) -> Cf {
        Cf(unsafe { CFRetain(self.0) })
    }
}

impl Cf {
    fn owned(r: Ref) -> Option<Cf> {
        (!r.is_null()).then_some(Cf(r))
    }
    fn str(s: &str) -> Cf {
        Cf(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0) })
    }
    fn attr(&self, name: &str) -> Option<Cf> {
        let name = Cf::str(name);
        let mut out: Ref = std::ptr::null();
        let status = unsafe { AXUIElementCopyAttributeValue(self.0, name.0, &mut out) };
        if status != 0 {
            if !out.is_null() {
                unsafe { CFRelease(out) };
            }
            return None;
        }
        Cf::owned(out)
    }
    /// An attribute, telling "it has none" (Ok(None): unsupported, or no value) from "asking failed" (Err: the
    /// app didn't answer, or another error).
    fn attr_checked(&self, name: &str) -> Result<Option<Cf>, i32> {
        const UNSUPPORTED: i32 = -25205;
        const NO_VALUE: i32 = -25212;
        let n = Cf::str(name);
        let mut out: Ref = std::ptr::null();
        let status = unsafe { AXUIElementCopyAttributeValue(self.0, n.0, &mut out) };
        match status {
            0 => Ok(Cf::owned(out)),
            UNSUPPORTED | NO_VALUE => {
                if !out.is_null() {
                    unsafe { CFRelease(out) };
                }
                Ok(None)
            }
            e => {
                if !out.is_null() {
                    unsafe { CFRelease(out) };
                }
                Err(e)
            }
        }
    }
    fn param(&self, name: &str, p: &Cf) -> Option<Cf> {
        let name = Cf::str(name);
        let mut out: Ref = std::ptr::null();
        let status = unsafe { AXUIElementCopyParameterizedAttributeValue(self.0, name.0, p.0, &mut out) };
        if status != 0 {
            if !out.is_null() {
                unsafe { CFRelease(out) };
            }
            return None;
        }
        Cf::owned(out)
    }
    fn set(&self, name: &str, v: Ref) -> bool {
        let name = Cf::str(name);
        unsafe { AXUIElementSetAttributeValue(self.0, name.0, v) == 0 }
    }
    fn string(&self) -> Option<String> {
        string(self.0)
    }
}

fn string(r: Ref) -> Option<String> {
    if r.is_null() || unsafe { CFGetTypeID(r) != CFStringGetTypeID() } {
        return None;
    }
    let size = unsafe { CFStringGetMaximumSizeForEncoding(CFStringGetLength(r), UTF8) } + 1;
    let mut buf = vec![0u8; size.max(1) as usize];
    if unsafe { CFStringGetCString(r, buf.as_mut_ptr() as *mut c_char, size, UTF8) } == 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    buf.truncate(end);
    String::from_utf8(buf).ok()
}

/// The items of a CF array, retained (the array may go first).
fn items(r: Ref) -> Vec<Cf> {
    if r.is_null() {
        return Vec::new();
    }
    (0..unsafe { CFArrayGetCount(r) }).filter_map(|i| Cf::owned(unsafe { CFRetain(CFArrayGetValueAtIndex(r, i)) })).collect()
}

fn ax_value<T: Default>(v: &Cf, kind: u32) -> Option<T> {
    if unsafe { CFGetTypeID(v.0) != AXValueGetTypeID() || AXValueGetType(v.0) != kind } {
        return None;
    }
    let mut out = T::default();
    unsafe { AXValueGetValue(v.0, kind, &mut out as *mut T as *mut c_void) }.then_some(out)
}

fn range_value(start: usize, end: usize) -> Cf {
    let r = CFRange { location: start as isize, length: end.saturating_sub(start) as isize };
    Cf(unsafe { AXValueCreate(AX_RANGE, &r as *const CFRange as *const c_void) })
}

/// The languages the person prefers, best first ("pt-BR", "en-US").
pub fn languages() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|l| l.to_string()).collect()
}

pub fn is_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Shows the system's "allow Accessibility" prompt (once per app signature).
pub fn prompt_trust() {
    unsafe {
        let keys = [kAXTrustedCheckOptionPrompt];
        let values = [kCFBooleanTrue];
        let d = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        AXIsProcessTrustedWithOptions(d);
        CFRelease(d);
    }
}

/// Apps whose tree was already switched on (Electron, Chrome build theirs only when asked).
/// And when: an app asked while it was still starting (Chrome opened while InMargin runs) ignores it, so one that has no
/// focused element is asked again, every few seconds.
static AWAKE: Mutex<Option<HashMap<i32, std::time::Instant>>> = Mutex::new(None);
const WAKE_AGAIN: std::time::Duration = std::time::Duration::from_secs(2);

/// Electron apps (Slack, VS Code…) and Chromium browsers expose their text only to assistive apps that say so.
/// `again`: the app showed no focused element, ask it once more (not more often than every `WAKE_AGAIN`).
fn wake(app: &Cf, pid: i32, again: bool) {
    let mut g = AWAKE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let map = g.get_or_insert_with(HashMap::new);
    let due = match map.get(&pid) {
        None => true,
        Some(at) => again && at.elapsed() >= WAKE_AGAIN,
    };
    if due {
        map.insert(pid, std::time::Instant::now());
        unsafe {
            app.set("AXManualAccessibility", kCFBooleanTrue);
            app.set("AXEnhancedUserInterface", kCFBooleanTrue);
        }
    }
}

const TEXT_ROLES: [&str; 4] = ["AXTextArea", "AXTextField", "AXComboBox", "AXSearchField"];

struct MarkerRef(Cf);
unsafe impl Send for MarkerRef {}
/// The text markers of the last field walked: (element hash, its text) → a marker per UTF-16 offset.
static MARKERS: Mutex<Option<((usize, String), Vec<MarkerRef>)>> = Mutex::new(None);

/// The focused element of the frontmost app.
#[derive(Clone)]
pub struct Element(Cf);
unsafe impl Send for Element {}
unsafe impl Sync for Element {}

pub fn bundle_of(pid: i32) -> String {
    use objc2_app_kit::NSRunningApplication;
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .and_then(|a| a.bundleIdentifier())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

pub fn frontmost_pid() -> Option<i32> {
    // The Accessibility API first: it is current. The workspace's answer (read off the main thread) can lag behind,
    // but it knows apps the Accessibility API doesn't (a second Chrome instance).
    let ax = Cf::owned(unsafe { AXUIElementCreateSystemWide() }).and_then(|sys| {
        unsafe { AXUIElementSetMessagingTimeout(sys.0, 0.25) };
        let app = sys.attr("AXFocusedApplication")?;
        let mut pid = 0;
        (unsafe { AXUIElementGetPid(app.0, &mut pid) } == 0).then_some(pid)
    });
    ax.or_else(|| {
        use objc2_app_kit::NSWorkspace;
        NSWorkspace::sharedWorkspace().frontmostApplication().map(|a| a.processIdentifier())
    })
}

/// The focused element of app `pid`, identified without reading its value. Call only for an app that may be read:
/// this switches on Chromium's and Electron's accessibility tree.
pub fn field(pid: i32) -> Option<(Field, Element)> {
    let app = Cf::owned(unsafe { AXUIElementCreateApplication(pid) })?;
    unsafe { AXUIElementSetMessagingTimeout(app.0, 0.25) };
    wake(&app, pid, false);
    let Some(el) = app.attr("AXFocusedUIElement") else {
        wake(&app, pid, true);
        return None;
    };
    unsafe { AXUIElementSetMessagingTimeout(el.0, 0.25) };
    // No subrole is normal (most fields); a failed question is not: then it may be a password field.
    let role = el.attr_checked("AXRole");
    let subrole = el.attr_checked("AXSubrole");
    let name = |r: &Result<Option<Cf>, i32>| r.as_ref().ok().and_then(|v| v.as_ref()).and_then(|v| v.string()).unwrap_or_default();
    let (role_s, subrole_s) = (name(&role), name(&subrole));
    let secure = if role_s == "AXSecureTextField" || subrole_s == "AXSecureTextField" {
        Secure::Yes
    } else if role.is_err() || subrole.is_err() {
        Secure::Unknown
    } else {
        Secure::No
    };
    let frame_of = |el: &Cf| {
        let pos = el.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT));
        let size = el.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE));
        pos.zip(size).map(|(p, s)| Rect { x: p.x, y: p.y, w: s.w, h: s.h })
    };
    // A native text view is as tall as its text: what is seen of it is the scroll area it sits in.
    let area = el.attr("AXParent").filter(|p| p.attr("AXRole").and_then(|r| r.string()).as_deref() == Some("AXScrollArea"));
    let frame = match (frame_of(&el), area.and_then(|a| frame_of(&a))) {
        (Some(f), Some(seen)) => f.within(&seen),
        (f, _) => f,
    };
    let id = (unsafe { CFHash(el.0) } as u64) ^ ((pid as u64) << 40);
    let is_text = TEXT_ROLES.contains(&role_s.as_str());
    Some((Field { pid, bundle: bundle_of(pid), role: role_s, is_text, secure, frame, id }, Element(el)))
}

/// A run of text and how it is laid out.
struct Laid {
    at: usize,
    run: Vec<u16>,
    pos: CGPoint,
    line_h: f64,
    font: f64,
    scale: f64,
    /// Where each line starts, in the run.
    breaks: Vec<usize>,
}

impl Laid {
    /// The part of `[start, end)` of the field's text that is in this run, a rectangle per line.
    fn place(&self, start: usize, end: usize) -> Vec<Rect> {
        let (a, b) = (start.saturating_sub(self.at).min(self.run.len()), end.saturating_sub(self.at).min(self.run.len()));
        let width = |from: usize, to: usize| measure(&String::from_utf16_lossy(&self.run[from..to]), self.font) * self.scale;
        (0..self.breaks.len())
            .filter_map(|n| {
                let (from, to) = (self.breaks[n], self.breaks.get(n + 1).copied().unwrap_or(self.run.len()));
                let (s, e) = (a.max(from), b.min(to));
                (s < e).then(|| Rect { x: self.pos.x + width(from, s), y: self.pos.y + n as f64 * self.line_h, w: width(s, e), h: self.line_h })
            })
            .collect()
    }
}

/// Where the lines of `run` start when it wraps at `max` points: kept for the last texts, since the same one is placed
/// again ten times a second.
fn wrap(run: &[u16], font: f64, max: f64) -> Vec<usize> {
    type Wrapped = (Vec<u16>, u64, u64, Vec<usize>);
    static LAST: Mutex<Vec<Wrapped>> = Mutex::new(Vec::new());
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(w) = last.iter().find(|w| w.0 == run && w.1 == font.to_bits() && w.2 == max.to_bits()) {
        return w.3.clone();
    }
    let (mut breaks, mut from, mut word) = (vec![0usize], 0usize, 0usize);
    for i in 0..run.len() {
        if run[i] == 0x20 {
            word = i + 1;
        } else if run.get(i + 1).is_none_or(|u| *u == 0x20) && word > from && measure(&String::from_utf16_lossy(&run[from..=i]), font) > max {
            from = word;
            breaks.push(from);
        }
    }
    if last.len() >= 16 {
        last.remove(0);
    }
    last.push((run.to_vec(), font.to_bits(), max.to_bits(), breaks.clone()));
    breaks
}

/// Apps that say yes to a new selected text and do nothing with it (Chromium's editable areas): not waited for twice.
static DEAF: Mutex<Vec<i32>> = Mutex::new(Vec::new());

impl Element {
    /// Reads the field identified as `f`: its text and selection (a text field's only). The caller has decided it may.
    pub fn read(&self, f: &Field) -> Focus {
        let (text, selection) = if f.is_text && f.secure == Secure::No {
            let sel = self.0.attr("AXSelectedTextRange").and_then(|v| ax_value::<CFRange>(&v, AX_RANGE));
            (self.text(), sel.map(|r| (r.location.max(0) as usize, (r.location + r.length).max(0) as usize)))
        } else {
            (None, None)
        };
        Focus { pid: f.pid, bundle: f.bundle.clone(), role: f.role.clone(), secure: f.secure != Secure::No, text, selection, frame: f.frame, id: f.id }
    }

    pub fn text(&self) -> Option<String> {
        let text = self.0.attr("AXValue").and_then(|v| v.string())?;
        Some(if self.shows_placeholder(&text) { String::new() } else { text })
    }

    /// Whether `text` is the placeholder of an empty field. Rich editors draw it in CSS inside the field, and Chromium
    /// reports it as the field's text: ChatGPT and Codex say "Work with ChatGPT" with nothing written.
    fn shows_placeholder(&self, text: &str) -> bool {
        let shown = text.trim();
        // Placeholders are short: a long text isn't worth the questions (this runs on every read).
        if shown.is_empty() || shown.len() > 200 {
            return false;
        }
        if self.0.attr("AXPlaceholderValue").and_then(|v| v.string()).is_some_and(|p| p.trim() == shown) {
            return true;
        }
        // Most editors declare nothing: they mark the editor, or its only paragraph, while it is empty.
        let marked = |el: &Cf| {
            let classes = el.attr("AXDOMClassList").map(|c| items(c.0)).unwrap_or_default();
            classes.iter().filter_map(|c| c.string()).any(|c| crate::EMPTY_CLASSES.contains(&c.as_str()))
        };
        marked(&self.0) || matches!(self.0.attr("AXChildren").map(|c| items(c.0)).unwrap_or_default().as_slice(), [only] if marked(only))
    }

    fn rect(&self, start: usize, end: usize) -> Option<Rect> {
        // Chromium answers AXBoundsForRange on an editable area with the whole window: its text lives in
        // AXStaticText children, which answer for their own text.
        let chromium = self.0.attr("ChromeAXNodeId").is_some();
        let r = if chromium {
            self.run_rect(start, end).or_else(|| self.marker_rect(start, end))
        } else {
            self.0.param("AXBoundsForRange", &range_value(start, end)).and_then(|v| ax_value::<CGRect>(&v, AX_RECT))
        }?;
        // An answer bigger than the field itself (Chromium's whole window) is no answer.
        let field = self.0.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE));
        if field.is_some_and(|f| r.size.w > f.w + 40.0 || r.size.h > f.h + 40.0) {
            return None;
        }
        (r.size.w > 0.0 || r.size.h > 0.0).then_some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.w, h: r.size.h })
    }

    /// Where the caret (or selection) is on screen, by Chromium's text markers.
    pub fn caret_rect(&self) -> Option<Rect> {
        let range = self.0.attr("AXSelectedTextMarkerRange")?;
        let v = self.0.param("AXBoundsForTextMarkerRange", &range)?;
        let r = ax_value::<CGRect>(&v, AX_RECT)?;
        Some(Rect { x: r.origin.x, y: r.origin.y, w: r.size.w, h: r.size.h })
    }

    /// The character at a point of the screen (AXRangeForPosition), as a UTF-16 offset.
    pub fn index_at(&self, x: f64, y: f64) -> Option<usize> {
        let p = CGPoint { x, y };
        let v = Cf(unsafe { AXValueCreate(AX_POINT, &p as *const CGPoint as *const c_void) });
        let r = self.0.param("AXRangeForPosition", &v)?;
        ax_value::<CFRange>(&r, AX_RANGE).map(|r| r.location.max(0) as usize)
    }

    /// How one range is placed, step by step (diagnostics).
    pub fn probe(&self, start: usize, end: usize) -> serde_json::Value {
        let r = |x: Option<CGRect>| x.map(|r| [r.origin.x, r.origin.y, r.size.w, r.size.h]);
        let text = self.text().unwrap_or_default();
        serde_json::json!({
            "chromium": self.0.attr("ChromeAXNodeId").is_some(),
            "run_rect": r(self.run_rect(start, end)),
            "marker_rect": r(self.marker_rect(start, end)),
            "rect": self.rect(start, end),
            "measure_all_15": measure(&text, 15.0),
            "measure_It_15": measure("It", 15.0),
            "caret": self.caret_rect(),
        })
    }

    /// The runs as (start, length, frame), for diagnostics.
    pub fn runs_info(&self) -> Vec<(usize, usize, Option<[f64; 4]>)> {
        self.runs().iter().map(|(el, at, len)| {
            let pos = el.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT));
            let size = el.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE));
            (*at, *len, pos.zip(size).map(|(p, s)| [p.x, p.y, s.w, s.h]))
        }).collect()
    }

    /// The text runs (AXStaticText descendants) of a Chromium field, each with where its text starts in the field's.
    fn runs(&self) -> Vec<(Cf, usize, usize)> {
        self.text().map(|t| self.runs_of(&t.encode_utf16().collect::<Vec<_>>())).unwrap_or_default()
    }

    fn runs_of(&self, units: &[u16]) -> Vec<(Cf, usize, usize)> {
        let mut out = Vec::new();
        let mut cursor = 0usize;
        fn collect(el: &Cf, depth: usize, out: &mut Vec<(Cf, String)>) {
            if depth > 6 {
                return;
            }
            for k in el.attr("AXChildren").map(|c| items(c.0)).unwrap_or_default() {
                if k.attr("AXRole").and_then(|r| r.string()).as_deref() == Some("AXStaticText") {
                    if let Some(v) = k.attr("AXValue").and_then(|v| v.string()) {
                        out.push((k, v));
                    }
                } else {
                    collect(&k, depth + 1, out);
                }
            }
        }
        let mut found = Vec::new();
        collect(&self.0, 0, &mut found);
        for (el, v) in found {
            let vu: Vec<u16> = v.encode_utf16().collect();
            if vu.is_empty() {
                continue;
            }
            // Where this run's text is in the field's, from where the last one ended (paragraph breaks between).
            let at = (cursor..=units.len().saturating_sub(vu.len())).find(|&i| units[i..i + vu.len()] == vu[..]);
            if let Some(at) = at {
                out.push((el, at, vu.len()));
                cursor = at + vu.len();
            }
        }
        out
    }

    /// The field's text as Chromium laid it out: read once, then any range is placed with no more questions. Chromium
    /// (Slack) doesn't say where words are, only where each run's box is: the words' places are measured (CoreText,
    /// calibrated to the run's real width) and, for a run that wraps, its lines laid out again the way the field does.
    fn laid(&self, units: &[u16]) -> Vec<Laid> {
        let field = self.0.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE));
        self.runs_of(units)
            .into_iter()
            .filter_map(|(el, at, len)| {
                let pos = el.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT))?;
                let size = el.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE))?;
                const LINE: f64 = 22.0;   // a line's height in a chat box at the usual 15 pt
                let lines = ((size.h / LINE).round() as usize).max(1);
                let line_h = size.h / lines as f64;
                let font = (line_h / 1.47).clamp(10.0, 24.0);
                let run = units.get(at..at + len)?.to_vec();
                // Wrapped: break at spaces where the field would (its width is the run's widest line).
                let breaks = if lines == 1 { vec![0] } else { wrap(&run, font, field.map_or(size.w, |s| (s.w - 26.0).max(size.w))) };
                let scale = if lines == 1 { size.w / measure(&String::from_utf16_lossy(&run), font).max(1.0) } else { 1.0 };
                Some(Laid { at, run, pos, line_h, font, scale, breaks })
            })
            .collect()
    }

    /// Where a range is inside one text run of a Chromium field.
    fn run_rect(&self, start: usize, end: usize) -> Option<CGRect> {
        let units: Vec<u16> = self.text()?.encode_utf16().collect();
        match self.laid(&units).iter().find(|l| start >= l.at && end <= l.at + l.run.len())?.place(start, end).as_slice() {
            [r] => Some(CGRect { origin: CGPoint { x: r.x, y: r.y }, size: CGSize { w: r.w, h: r.h } }),
            _ => None,   // spans lines
        }
    }

    /// Where each range of `text` is on screen, a rectangle per line; None when the field holds another text by now. A
    /// Chromium field is read once for all of them: asking per range, every tick, slowed the app being written in.
    pub fn bounds_all(&self, text: &str, ranges: &[(usize, usize)]) -> Option<Vec<Vec<Rect>>> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let laid = if self.0.attr("ChromeAXNodeId").is_some() { self.laid(&units) } else { Vec::new() };
        let out = ranges
            .iter()
            .map(|&(a, b)| {
                if laid.is_empty() {
                    return self.bounds(a, b);
                }
                let mut lines: Vec<Rect> = Vec::new();
                for r in laid.iter().flat_map(|l| l.place(a, b)) {
                    match lines.last_mut() {
                        // Partly bold: two runs on one line.
                        Some(l) if (l.y - r.y).abs() < r.h * 0.5 => l.w = (l.x + l.w).max(r.x + r.w) - l.x,
                        _ => lines.push(r),
                    }
                }
                lines
            })
            .collect();
        self.text().is_some_and(|t| crate::loose(&t).trim_end() == crate::loose(text).trim_end()).then_some(out)
    }

    /// The runs of plain text that can be written over at once, as (start, length): a mention, a link, bold words and each
    /// paragraph are runs of their own. Only Chromium tells them; elsewhere fixes are quick to write one by one.
    pub fn pieces(&self) -> Vec<(usize, usize)> {
        if self.0.attr("ChromeAXNodeId").is_none() {
            return Vec::new();
        }
        self.runs().into_iter().map(|(_, at, len)| (at, len)).collect()
    }

    /// The caret, or the selection's end, as the app counts.
    pub fn caret(&self) -> Option<usize> {
        self.0.attr("AXSelectedTextRange").and_then(|v| ax_value::<CFRange>(&v, AX_RANGE)).map(|r| (r.location + r.length).max(0) as usize)
    }

    /// Bounds of a range inside one text run, asked of the run (Chromium): it answers the same box for any range, so
    /// unused; kept for apps that do.
    #[allow(dead_code)]
    fn run_rect_asked(&self, start: usize, end: usize) -> Option<CGRect> {
        let runs = self.runs();
        let (el, at, len) = runs.iter().find(|(_, at, len)| start >= *at && end <= at + len)?;
        let local = range_value(start - at, end - at);
        let v = el.param("AXBoundsForRange", &local).and_then(|v| ax_value::<CGRect>(&v, AX_RECT));
        if let Some(r) = v.filter(|r| r.size.w > 0.0 && r.size.w < 4000.0) {
            return Some(r);
        }
        // No answer: estimate inside the run's own frame, by the share of its characters (one line runs).
        let pos = el.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT))?;
        let size = el.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE))?;
        let per = size.w / (*len).max(1) as f64;
        Some(CGRect { origin: CGPoint { x: pos.x + per * (start - at) as f64, y: pos.y }, size: CGSize { w: per * (end - start) as f64, h: size.h } })
    }

    /// Chromium and Electron apps (Slack) answer ranges only as "text markers": the field's start marker, walked
    /// forward one character at a time to each end, then the bounds of the range between them. The walk is kept per
    /// text (markers for every offset), so each range is one call after the first.
    fn marker_rect(&self, start: usize, end: usize) -> Option<CGRect> {
        let text = self.text()?;
        let len = text.encode_utf16().count();
        if end > len {
            return None;
        }
        let mut cache = MARKERS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let key = (unsafe { CFHash(self.0 .0) }, text.clone());
        if cache.as_ref().map(|(k, _)| k) != Some(&key) {
            let mut marks = Vec::with_capacity(len + 1);
            let mut m = self.0.attr("AXStartTextMarker")?;
            marks.push(MarkerRef(m.clone()));
            for _ in 0..len {
                m = self.0.param("AXNextTextMarkerForTextMarker", &m)?;
                marks.push(MarkerRef(m.clone()));
            }
            *cache = Some((key, marks));
        }
        let marks = &cache.as_ref()?.1;
        let pair = [marks.get(start)?.0 .0, marks.get(end)?.0 .0];
        let arr = Cf(unsafe { CFArrayCreate(std::ptr::null(), pair.as_ptr(), 2, &kCFTypeArrayCallBacks) });
        let range = self.0.param("AXTextMarkerRangeForUnorderedTextMarkers", &arr)?;
        let v = self.0.param("AXBoundsForTextMarkerRange", &range)?;
        ax_value::<CGRect>(&v, AX_RECT)
    }

    /// Where `[start, end)` is on screen: one rectangle per line it covers. When the whole range has no answer, or
    /// spans lines, character by character, grouped by line.
    pub fn bounds(&self, start: usize, end: usize) -> Vec<Rect> {
        let all = self.rect(start, end);
        let first = self.rect(start, start + 1);
        match (all, first) {
            (Some(all), Some(first)) if all.h <= first.h * 1.5 => return vec![all],
            (Some(all), None) => return vec![all],
            _ => {}
        }
        let Some(first) = first.or_else(|| (start..end).find_map(|i| self.rect(i, i + 1))) else { return Vec::new() };
        let mut lines: Vec<Rect> = Vec::new();
        for i in start..end {
            let Some(c) = self.rect(i, i + 1) else { continue };
            if c.w <= 0.0 {
                continue;
            }
            match lines.last_mut() {
                Some(l) if (l.y - c.y).abs() < first.h * 0.5 => {
                    let right = (l.x + l.w).max(c.x + c.w);
                    l.x = l.x.min(c.x);
                    l.w = right - l.x;
                }
                _ => lines.push(c),
            }
        }
        lines
    }

    /// The element's subtree, a few levels deep: role, frame, value (diagnostics).
    pub fn tree(&self, depth: usize) -> serde_json::Value {
        fn walk(el: &Cf, depth: usize) -> serde_json::Value {
            let role = el.attr("AXRole").and_then(|r| r.string()).unwrap_or_default();
            let value = el.attr("AXValue").and_then(|v| v.string()).map(|v| v.chars().take(80).collect::<String>());
            let pos = el.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT));
            let size = el.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE));
            let kids: Vec<serde_json::Value> = if depth == 0 { Vec::new() } else {
                el.attr("AXChildren").map(|c| items(c.0)).unwrap_or_default().iter().take(30).map(|k| walk(k, depth - 1)).collect()
            };
            let placeholder = el.attr("AXPlaceholderValue").and_then(|v| v.string());
            let class: Vec<String> = el.attr("AXDOMClassList").map(|c| items(c.0)).unwrap_or_default().iter().filter_map(|c| c.string()).collect();
            serde_json::json!({ "role": role, "value": value, "placeholder": placeholder, "class": class,
                "frame": pos.zip(size).map(|(p, s)| [p.x, p.y, s.w, s.h]), "children": kids })
        }
        walk(&self.0, depth)
    }

    /// The page the element is on: the outermost web area above it (a field in a frame belongs to the page around
    /// it) and its AXURL, else its window's AXDocument (Safari's). Asks only the element's ancestors, never its value.
    pub fn page(&self) -> Page {
        let mut cur = Some(self.0.clone());
        let mut area = None;
        for _ in 0..80 {
            let Some(e) = cur else { break };
            match e.attr("AXRole").and_then(|r| r.string()).as_deref() {
                Some("AXWebArea") => area = Some(e.clone()),
                Some("AXWindow") | Some("AXApplication") => break,
                _ => {}
            }
            cur = e.attr("AXParent");
        }
        let Some(area) = area else { return Page::NotWeb };
        let url = |v: Cf| {
            if unsafe { CFGetTypeID(v.0) == CFURLGetTypeID() } { string(unsafe { CFURLGetString(v.0) }) } else { v.string() }
        };
        let found = area.attr("AXURL").and_then(url).filter(|u| u.contains("://"))
            .or_else(|| self.0.attr("AXWindow").and_then(|w| w.attr("AXDocument")).and_then(url).filter(|u| u.contains("://")));
        found.map(Page::Url).unwrap_or(Page::Unknown)
    }

    /// What the element answers to: its attributes, and its parameterized ones (diagnostics).
    pub fn describe(&self) -> (Vec<String>, Vec<String>) {
        let list = |f: unsafe extern "C" fn(Ref, *mut Ref) -> i32| {
            let mut out: Ref = std::ptr::null();
            if unsafe { f(self.0 .0, &mut out) } != 0 || out.is_null() {
                return Vec::new();
            }
            let arr = Cf(out);
            (0..unsafe { CFArrayGetCount(arr.0) }).filter_map(|i| string(unsafe { CFArrayGetValueAtIndex(arr.0, i) })).collect()
        };
        (list(AXUIElementCopyAttributeNames), list(AXUIElementCopyParameterizedAttributeNames))
    }

    /// Selects `[start, end)` and returns once the app reports that range as its selection (Chromium applies it a
    /// moment after the call), or false if it doesn't within 200 ms.
    fn select(&self, start: usize, end: usize) -> bool {
        if !self.0.set("AXSelectedTextRange", range_value(start, end).0) {
            return false;
        }
        for _ in 0..10 {
            let now = self.0.attr("AXSelectedTextRange").and_then(|v| ax_value::<CFRange>(&v, AX_RANGE));
            if now.is_some_and(|r| r.location.max(0) as usize == start && (r.location + r.length).max(0) as usize == end) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// Whether the app's selection is `original` (by its selected text; else by its range, `at`). Asked once
    /// `select` has returned, so the selection is the one asked for.
    fn selected_is(&self, original: &str, at: (usize, usize)) -> bool {
        match self.0.attr("AXSelectedText").and_then(|v| v.string()) {
            Some(t) => crate::loose(&t) == crate::loose(original),
            None => self.0.attr("AXSelectedTextRange").and_then(|v| ax_value::<CFRange>(&v, AX_RANGE))
                .is_some_and(|r| r.location.max(0) as usize == at.0 && (r.location + r.length).max(0) as usize == at.1),
        }
    }

    /// Selects `[start, end)` of the text `before`, which reads as `original`; the range as the app counts it, which can
    /// differ after a line break, an emoji or a mention.
    fn find(&self, before: &str, start: usize, end: usize, original: &str) -> Option<(usize, usize)> {
        let try_at = |d: isize| {
            let (a, b) = (start.checked_add_signed(d)?, end.checked_add_signed(d)?);
            (self.select(a, b) && self.selected_is(original, (a, b))).then_some((a, b))
        };
        // What a window around the words reads as says how far off the app counts. Within the text by either count: an
        // editor that doesn't count line breaks (Slack's) ends sooner, and Chromium ignores a selection past the end,
        // which takes `select` its whole wait to know.
        let len = before.encode_utf16().count();
        let last = len - before.matches('\n').count().min(len);
        let (from, to) = (start.saturating_sub(40), (end + 40).min(last));
        let by_window = || {
            if from >= to || !self.select(from, to) {
                return None;
            }
            let near = self.0.attr("AXSelectedText").and_then(|v| v.string())?;
            crate::shift_in(before, start, end, &near, from).and_then(try_at)
        };
        let found = if end > last { by_window().or_else(|| try_at(0)) } else { try_at(0).or_else(by_window) };
        if found.is_some() {
            return found;
        }
        crate::shifts(before, start).into_iter().filter(|d| *d != 0).find_map(try_at)
    }

    /// A web page's field (Chromium, Electron, WebKit): its value is a flattening of its content; setting it whole would
    /// lose line breaks and formatting.
    fn is_web(&self) -> bool {
        self.0.attr("ChromeAXNodeId").is_some() || self.0.attr("AXDOMIdentifier").is_some() || self.0.attr("AXDOMClassList").is_some()
    }

    /// Replaces `original`, which was at `[start, end)`, with `with`. Writes only where `original` is now (found again
    /// if the text moved; refused if it's gone), and only once the app has selected exactly those words (an app may
    /// count line breaks differently in its selection: nearby shifts are tried). Then, in turn: the Accessibility
    /// API's selected text; pasting over the selection (the clipboard is put back); the whole value (not a web page's).
    /// Ok when the text then reads as expected, else what each way did.
    pub fn replace(&self, start: usize, end: usize, original: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        let (start, end) = crate::relocate(&before, start, end, original).ok_or("the words to fix aren't in the field anymore")?;
        self.write(before, start, end, original, with, true)
    }

    /// The same for a fix nobody asked for: only through Accessibility, never the clipboard.
    pub fn replace_quietly(&self, start: usize, end: usize, original: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        let (start, end) = crate::relocate(&before, start, end, original).ok_or("the words to fix aren't in the field anymore")?;
        self.write(before, start, end, original, with, false)
    }

    /// Replaces the whole text, only if it is exactly `current` now (a version was written for it; anything typed
    /// since, even what the engine hasn't seen yet, refuses it). In a web page's field only the words that differ are
    /// written: over the whole, mentions and links would become plain text and empty lines would go, and Chromium
    /// doesn't select a whole text that has a link.
    pub fn replace_all(&self, current: &str, with: &str) -> Result<(), String> {
        let Some(before) = self.text() else { return Err("no text".into()) };
        if before != current {
            return Err("the field's text changed".into());
        }
        if self.is_web() && !crate::loose(&before).trim().is_empty() {
            return crate::apply(self, &crate::changes(&before, with)).into_iter().collect();
        }
        let len = before.encode_utf16().count();
        self.write(before, 0, len, current, with, true)
    }

    /// Whether this element still has its app's keyboard focus: the keyboard is used only then (two fields of one app
    /// share a pid).
    fn has_focus(&self) -> bool {
        let mut pid = 0;
        if unsafe { AXUIElementGetPid(self.0 .0, &mut pid) } != 0 {
            return false;
        }
        let Some(app) = Cf::owned(unsafe { AXUIElementCreateApplication(pid) }) else { return false };
        app.attr("AXFocusedUIElement").is_some_and(|f| unsafe { CFEqual(f.0, self.0 .0) } != 0) && frontmost_pid() == Some(pid)
    }

    fn write(&self, before: String, start: usize, end: usize, original: &str, with: &str, by_hand: bool) -> Result<(), String> {
        let expected = splice(&before, start, end, with);
        // An editable web block may read with a trailing line break of its own: compared without it.
        let want = crate::loose(&expected).trim_end().to_string();
        let wait_for = |ms: u64| {
            let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            loop {
                if self.text().is_some_and(|t| crate::loose(&t).trim_end() == want) {
                    return true;
                }
                if std::time::Instant::now() >= until {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
        };
        let mut tried = Vec::new();
        let at = self.find(&before, start, end, original);
        let mut pid = 0;
        unsafe { AXUIElementGetPid(self.0 .0, &mut pid) };
        let chromium = self.0.attr("ChromeAXNodeId").is_some();
        let selected = at.is_some();
        tried.push(format!("select:{selected}"));
        if let Some((sa, sb)) = at {
            crate::write_delay();
            // The last look before writing: the same text, and the words still selected. Anything else (typed, moved
            // meanwhile) stops here, without trying another way.
            if self.text().as_deref() != Some(before.as_str()) || !self.selected_is(original, (sa, sb)) {
                return Err("the field changed before the fix was written".into());
            }
            if !chromium {
                // WebKit (Safari, Mail, web views) takes no selected text: its text operation replaces the selection's
                // marker range in place, keeping the rest of the content (line breaks, formatting) as it was.
                if self.text().as_deref() == Some(before.as_str()) && self.select(sa, sb) && self.selected_is(original, (sa, sb)) {
                    if let Some(range) = self.0.attr("AXSelectedTextMarkerRange") {
                        let ranges = unsafe { Cf(CFArrayCreate(std::ptr::null(), [range.0].as_ptr(), 1, &kCFTypeArrayCallBacks)) };
                        // Not "smart": that would recase the words and move spaces (I’m agree → I Agree).
                        let (k1, k2, k3, k4) = (Cf::str("AXTextOperationMarkerRanges"), Cf::str("AXTextOperationType"), Cf::str("AXTextOperationReplacementString"), Cf::str("AXTextOperationSmartReplace"));
                        let (kind, text) = (Cf::str("TextOperationReplacePreserveCase"), Cf::str(with));
                        let keys = [k1.0, k2.0, k3.0, k4.0];
                        let values = [ranges.0, kind.0, text.0, unsafe { kCFBooleanFalse }];
                        let op = unsafe { Cf(CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 4, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks)) };
                        let r = self.0.param("AXTextOperation", &op);
                        tried.push(format!("text-operation:{}", r.is_some()));
                        if wait_for(300) {
                            return Ok(());
                        }
                    }
                }
            }
            // Each next way only over the text as it was: a way that wrote something else stops here.
            if self.text().as_deref() != Some(before.as_str()) {
                return Err(format!("{} wrote something else", tried.join(" ")));
            }
            if !self.selected_is(original, (sa, sb)) {
                return Err("the field changed before the fix was written".into());
            }
            // (With nobody asking, there is no other way: tried every time.)
            let deaf = chromium && by_hand && DEAF.lock().unwrap_or_else(std::sync::PoisonError::into_inner).contains(&pid);
            if !deaf {
                let s = Cf::str(with);
                let set = self.0.set("AXSelectedText", s.0);
                tried.push(format!("selected-text:{set}"));
                if set && wait_for(150) {
                    return Ok(());
                }
            }
            if by_hand && self.text().as_deref() == Some(before.as_str()) && self.has_focus() && self.select(sa, sb) && self.selected_is(original, (sa, sb)) {
                tried.push("paste".into());
                if paste(with, || wait_for(1500)) {
                    if chromium && !deaf {
                        let mut d = DEAF.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                        d.retain(|p| *p != pid);
                        d.push(pid);
                    }
                    return Ok(());
                }
            }
        }
        if self.text().as_deref() == Some(before.as_str()) && !self.is_web() {
            let v = Cf::str(&expected);
            let set = self.0.set("AXValue", v.0);
            tried.push(format!("value:{set}"));
            if set && wait_for(200) {
                let caret = start + with.encode_utf16().count();
                self.select(caret, caret);
                return Ok(());
            }
        }
        Err(tried.join(" "))
    }

    /// Puts the caret back after a fix nobody asked for.
    pub fn caret_to(&self, at: usize) {
        self.0.set("AXSelectedTextRange", range_value(at, at).0);
    }

    /// The conversation this field answers: the text on screen above it and over the same columns, oldest first. Asked
    /// only for apps the person switched on. Password fields, what is typed in other fields and toolbars are left out.
    /// Climbs from the field and reads the newest first, so a long history costs no more than `NODES` and `FOR`.
    pub fn conversation(&self) -> Option<String> {
        const CHARS: usize = 2000;
        const NODES: usize = 4000;
        const FOR: std::time::Duration = std::time::Duration::from_millis(700);
        const SKIP: [&str; 8] = ["AXTextField", "AXTextArea", "AXComboBox", "AXToolbar", "AXMenu", "AXMenuBar", "AXMenuButton", "AXPopUpButton"];
        let frame_of = |e: &Cf| Some((e.attr("AXPosition").and_then(|v| ax_value::<CGPoint>(&v, AX_POINT))?, e.attr("AXSize").and_then(|v| ax_value::<CGSize>(&v, AX_SIZE))?));
        let (fp, fs) = frame_of(&self.0)?;
        let top = self.0.attr("AXWindow").and_then(|w| frame_of(&w)).map_or(0.0, |(p, _)| p.y);
        struct Walk<'a> {
            found: Vec<crate::Line>,
            chars: usize,
            nodes: usize,
            until: std::time::Instant,
            keep: &'a dyn Fn(&Cf) -> Option<(f64, f64)>,
        }
        fn walk(e: &Cf, w: &mut Walk, depth: usize) {
            if depth == 0 || w.nodes == 0 || w.chars >= CHARS || std::time::Instant::now() > w.until {
                return;
            }
            w.nodes -= 1;
            let role = e.attr("AXRole").and_then(|r| r.string()).unwrap_or_default();
            if SKIP.contains(&role.as_str()) {
                return;
            }
            if role == "AXStaticText" {
                let text = e.attr("AXValue").and_then(|v| v.string()).unwrap_or_default();
                if let Some((x, y)) = (w.keep)(e).filter(|_| !text.trim().is_empty()) {
                    w.chars += text.chars().count();
                    w.found.push(crate::Line { x, y, text });
                }
                return;
            }
            for k in e.attr("AXChildren").map(|c| items(c.0)).unwrap_or_default().iter().rev() {
                walk(k, w, depth - 1);
            }
        }
        // Whole, above the field, inside the window, and over the field's columns (a list of channels beside it isn't).
        let keep = |e: &Cf| {
            let (p, s) = frame_of(e)?;
            let middle = p.x + s.w.min(200.0) / 2.0;
            (s.h > 0.0 && p.y >= top && p.y + s.h <= fp.y + 4.0 && middle >= fp.x - 60.0 && middle <= fp.x + fs.w + 40.0).then_some((p.x, p.y))
        };
        let mut w = Walk { found: Vec::new(), chars: 0, nodes: NODES, until: std::time::Instant::now() + FOR, keep: &keep };
        let mut from = self.0.clone();
        for _ in 0..40 {
            let Some(parent) = from.attr("AXParent") else { break };
            if matches!(parent.attr("AXRole").and_then(|r| r.string()).as_deref(), None | Some("AXApplication")) {
                break;
            }
            for k in parent.attr("AXChildren").map(|c| items(c.0)).unwrap_or_default().iter().rev() {
                if unsafe { CFEqual(k.0, from.0) } == 0 {
                    walk(k, &mut w, 60);
                }
            }
            // Enough messages: what is further out is the window around them.
            if w.chars >= 400 || w.nodes == 0 || std::time::Instant::now() > w.until {
                break;
            }
            from = parent;
        }
        crate::lines(w.found, CHARS)
    }

    /// Replaces the whole text.
    pub fn set_text(&self, text: &str) -> Result<(), String> {
        let now = self.text().unwrap_or_default();
        self.replace_all(&now, text)
    }
}

fn splice(s: &str, start: usize, end: usize, with: &str) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    let mut out: Vec<u16> = u[..start.min(u.len())].to_vec();
    out.extend(with.encode_utf16());
    out.extend(&u[end.min(u.len())..]);
    String::from_utf16_lossy(&out)
}

/// Types `text` with ⌘V, then puts the clipboard back as it was: only once the text `landed` (or never will), since a
/// busy app reads the clipboard late and would paste what the person had copied before.
fn paste(text: &str, landed: impl FnOnce() -> bool) -> bool {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
    use objc2_foundation::NSString;
    let pb = NSPasteboard::generalPasteboard();
    let kind = unsafe { NSPasteboardTypeString };
    let saved = pb.stringForType(kind);
    pb.clearContents();
    pb.setString_forType(&NSString::from_str(text), kind);
    const V: u16 = 9;
    const COMMAND: u64 = 1 << 20;
    unsafe {
        for down in [true, false] {
            let e = CGEventCreateKeyboardEvent(std::ptr::null(), V, down);
            CGEventSetFlags(e, COMMAND);
            CGEventPost(0, e);
            CFRelease(e);
        }
    }
    let ok = landed();
    pb.clearContents();
    if let Some(s) = saved {
        pb.setString_forType(&s, kind);
    }
    ok
}

/// The mouse, in the same coordinates as element frames.
/// How long since a key was last pressed, anywhere.
pub fn idle() -> std::time::Duration {
    const KEY_DOWN: u32 = 10;
    std::time::Duration::from_secs_f64(unsafe { CGEventSourceSecondsSinceLastEventType(0, KEY_DOWN) }.clamp(0.0, 86_400.0))
}

/// Whose window is at this point: the topmost ordinary one (not what floats over everything, as our card, or the menu
/// bar). Only windows' places and owners are asked, which needs no permission.
pub fn window_owner_at(x: f64, y: f64) -> Option<i32> {
    const ON_SCREEN: u32 = 1;
    const SINT32: isize = 3;
    let list = Cf::owned(unsafe { CGWindowListCopyWindowInfo(ON_SCREEN, 0) })?;
    let (layer, owner, bounds) = (Cf::str("kCGWindowLayer"), Cf::str("kCGWindowOwnerPID"), Cf::str("kCGWindowBounds"));
    let number = |d: &Cf, key: &Cf| {
        let (v, mut n) = (unsafe { CFDictionaryGetValue(d.0, key.0) }, 0i32);
        (!v.is_null() && unsafe { CFNumberGetValue(v, SINT32, &mut n as *mut i32 as *mut c_void) }).then_some(n)
    };
    items(list.0).iter().find_map(|w| {
        let (b, mut r) = (unsafe { CFDictionaryGetValue(w.0, bounds.0) }, CGRect::default());
        let here = !b.is_null() && unsafe { CGRectMakeWithDictionaryRepresentation(b, &mut r) }
            && x >= r.origin.x && x < r.origin.x + r.size.w && y >= r.origin.y && y < r.origin.y + r.size.h;
        (here && number(w, &layer) == Some(0)).then(|| number(w, &owner)).flatten()
    })
}

pub fn mouse() -> (f64, f64) {
    unsafe {
        let e = CGEventCreate(std::ptr::null());
        if e.is_null() {
            return (0.0, 0.0);
        }
        let p = CGEventGetLocation(e);
        CFRelease(e);
        (p.x, p.y)
    }
}

/// Brings an app back to the front (after a click in our card took it away).
pub fn activate(pid: i32) {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    if let Some(a) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
        #[allow(deprecated)]
        a.activateWithOptions(NSApplicationActivationOptions::ActivateIgnoringOtherApps);
    }
}

/// Where synthetic keys go: the app that has the keyboard, or one process directly (tests: nothing else can get them).
#[derive(Clone, Copy)]
pub enum Target {
    Focused,
    Pid(i32),
}

fn post(e: Ref, to: Target) {
    unsafe {
        match to {
            Target::Focused => CGEventPost(0, e),
            Target::Pid(pid) => CGEventPostToPid(pid, e),
        }
    }
}

/// Types text one character at a time, as a keyboard would (tests, the lab).
pub fn type_text(text: &str, delay: std::time::Duration, to: Target) {
    for ch in text.encode_utf16().collect::<Vec<u16>>().chunks(1) {
        if ch == [10] {
            key(36, 0, to);
        } else {
            for down in [true, false] {
                unsafe {
                    let e = CGEventCreateKeyboardEvent(std::ptr::null(), 0, down);
                    CGEventKeyboardSetUnicodeString(e, ch.len(), ch.as_ptr());
                    post(e, to);
                    CFRelease(e);
                }
            }
        }
        std::thread::sleep(delay);
    }
}

/// Presses a key (a virtual key code: 36 is Return, 51 Delete) with modifier flags (1 << 20 is ⌘).
pub fn key(code: u16, flags: u64, to: Target) {
    for down in [true, false] {
        unsafe {
            let e = CGEventCreateKeyboardEvent(std::ptr::null(), code, down);
            if flags != 0 {
                CGEventSetFlags(e, flags);
            }
            post(e, to);
            CFRelease(e);
        }
    }
}

/// The process of a running app, by bundle id.
pub fn pid_of(bundle: &str) -> Option<i32> {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle)).firstObject().map(|a| a.processIdentifier())
}

/// Brings the app with this bundle id to the front through the Accessibility API (works where a plain activation is
/// refused by macOS). True when it is in front afterwards.
pub fn bring_to_front(bundle: &str) -> bool {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;
    let apps = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(bundle));
    let Some(a) = apps.firstObject() else { return false };
    bring_pid_to_front(a.processIdentifier())
}

/// Brings one process's app to the front (Accessibility's AXFrontmost).
pub fn bring_pid_to_front(pid: i32) -> bool {
    if let Some(app) = Cf::owned(unsafe { AXUIElementCreateApplication(pid) }) {
        unsafe { app.set("AXFrontmost", kCFBooleanTrue) };
    }
    for _ in 0..20 {
        if frontmost_pid() == Some(pid) {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// The bundle id of the app in front.
pub fn frontmost_bundle() -> Option<String> {
    frontmost_pid().map(bundle_of)
}

/// Whether this app may post keyboard events (Accessibility, as macOS checks it for posting).
pub fn can_post() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}

pub fn request_post() -> bool {
    unsafe { CGRequestPostEventAccess() }
}

/// Every display, in the same coordinates as element frames (global, origin at the main display's top left).
/// Where our windows may go on each screen: its visible frame (without the menu bar and the Dock, wherever the Dock is),
/// in the Accessibility API's coordinates (top left of the main screen, y down). A card placed by the whole display
/// can end up under the Dock, out of reach (it can't be moved).
pub fn screens() -> Vec<Rect> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSRect;
    let visible: Vec<Rect> = unsafe {
        let all: *mut AnyObject = msg_send![class!(NSScreen), screens];
        let n: usize = if all.is_null() { 0 } else { msg_send![all, count] };
        let main_h = if n > 0 {
            let first: *mut AnyObject = msg_send![all, objectAtIndex: 0usize];
            let f: NSRect = msg_send![first, frame];
            f.size.height
        } else {
            0.0
        };
        (0..n)
            .map(|i| {
                let s: *mut AnyObject = msg_send![all, objectAtIndex: i];
                let v: NSRect = msg_send![s, visibleFrame];
                Rect { x: v.origin.x, y: main_h - v.origin.y - v.size.height, w: v.size.width, h: v.size.height }
            })
            .filter(|r| r.w > 0.0 && r.h > 0.0)
            .collect()
    };
    if !visible.is_empty() {
        return visible;
    }
    displays()
}

/// Each display's whole bounds.
fn displays() -> Vec<Rect> {
    let mut ids = [0u32; 16];
    let mut n = 0u32;
    if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != 0 {
        return Vec::new();
    }
    ids[..n as usize]
        .iter()
        .map(|&d| {
            let b = unsafe { CGDisplayBounds(d) };
            Rect { x: b.origin.x, y: b.origin.y, w: b.size.w, h: b.size.h }
        })
        .collect()
}

/// The roles at a screen point (element frame coordinates), from the element hit up to a few of its parents.
pub fn roles_at(x: f64, y: f64) -> Vec<String> {
    let Some(sys) = Cf::owned(unsafe { AXUIElementCreateSystemWide() }) else { return Vec::new() };
    unsafe { AXUIElementSetMessagingTimeout(sys.0, 0.5) };
    let mut out: Ref = std::ptr::null();
    // A web view builds its accessibility tree on the first question: that one can time out, the next answers.
    if unsafe { AXUIElementCopyElementAtPosition(sys.0, x as f32, y as f32, &mut out) } != 0
        && unsafe { AXUIElementCopyElementAtPosition(sys.0, x as f32, y as f32, &mut out) } != 0
    {
        return Vec::new();
    }
    let mut roles = Vec::new();
    let mut el = Cf::owned(out);
    for _ in 0..4 {
        let Some(e) = el else { break };
        roles.push(e.attr("AXRole").and_then(|r| r.string()).unwrap_or_default());
        el = e.attr("AXParent");
    }
    roles
}

/// Whether what is at a screen point is a button, or inside one (a button's icon or label answers the hit test in
/// Electron and web apps): a click there may be sending a message.
pub fn button_at(x: f64, y: f64) -> bool {
    roles_at(x, y).iter().any(|r| r == "AXButton")
}

/// Whether the left mouse button is down now.
pub fn mouse_down() -> bool {
    unsafe { CGEventSourceButtonState(0, 0) }
}

/// An app's name as people see it ("Slack"), by process.
pub fn name_of(pid: i32) -> String {
    use objc2_app_kit::NSRunningApplication;
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).and_then(|a| a.localizedName()).map(|s| s.to_string()).unwrap_or_default()
}

#[link(name = "NaturalLanguage", kind = "framework")]
unsafe extern "C" {}

/// The language a text is mostly in ("en", "pt"…), on-device (NaturalLanguage). None when it can't tell.
pub fn language(text: &str) -> Option<String> {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSString;
    let s = NSString::from_str(text);
    let lang: *mut AnyObject = unsafe { msg_send![class!(NLLanguageRecognizer), dominantLanguageForString: &*s] };
    if lang.is_null() {
        return None;
    }
    let lang: &NSString = unsafe { &*(lang as *const NSString) };
    Some(lang.to_string())
}

/// A word the system's spell checker doesn't know, with its first suggestion. UTF-16 offsets.
pub struct Misspelling {
    pub start: usize,
    pub end: usize,
    pub word: String,
    pub guess: String,
}

/// Misspelled words, by the macOS spell checker (local, the user's own dictionary included). AppKit: call it on the
/// main thread.
pub fn misspellings(text: &str, lang: &str) -> Vec<Misspelling> {
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSArray, NSRange, NSString};
    let checker: *mut AnyObject = unsafe { msg_send![class!(NSSpellChecker), sharedSpellChecker] };
    if checker.is_null() {
        return Vec::new();
    }
    let s = NSString::from_str(text);
    let lang = NSString::from_str(lang);
    let len = s.length();
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < len {
        let r: NSRange = unsafe {
            msg_send![checker, checkSpellingOfString: &*s, startingAt: at as isize, language: &*lang, wrap: Bool::NO,
                      inSpellDocumentWithTag: 0isize, wordCount: std::ptr::null_mut::<isize>()]
        };
        if r.length == 0 || r.location >= len {
            break;
        }
        let guesses: *mut NSArray<NSString> = unsafe {
            msg_send![checker, guessesForWordRange: r, inString: &*s, language: &*lang, inSpellDocumentWithTag: 0isize]
        };
        let guess = if guesses.is_null() { None } else { unsafe { &*guesses }.firstObject().map(|g| g.to_string()) };
        let units: Vec<u16> = text.encode_utf16().collect();
        let word = String::from_utf16_lossy(&units[r.location..(r.location + r.length).min(units.len())]);
        if let Some(guess) = guess {
            out.push(Misspelling { start: r.location, end: r.location + r.length, word, guess });
        }
        at = r.location + r.length;
    }
    out
}

/// Whether a key (virtual key code) is down now.
pub fn key_down(code: u16) -> bool {
    unsafe { CGEventSourceKeyState(0, code) }
}

/// The width of a text in the system's UI font at a size, in points (CoreText; any thread).
fn measure(text: &str, size: f64) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    unsafe {
        let name = Cf::str(".AppleSystemUIFont");
        let font = Cf(CTFontCreateWithName(name.0, size, std::ptr::null()));
        let keys = [kCTFontAttributeName];
        let values = [font.0];
        let attrs = Cf(CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks));
        let s = Cf::str(text);
        let attributed = Cf(CFAttributedStringCreate(std::ptr::null(), s.0, attrs.0));
        let line = Cf(CTLineCreateWithAttributedString(attributed.0));
        CTLineGetTypographicBounds(line.0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
    }
}
