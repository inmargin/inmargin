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

/// Text as two APIs may each tell it, made comparable: line breaks as one `\n`, typographic quotes as plain ones,
/// no-break spaces (a rich editor's own) as spaces, no `GUARD`s.
pub fn loose(s: &str) -> String {
    s.replace(GUARD, "").replace("\r\n", "\n").replace('\r', "\n").replace('\u{a0}', " ").replace(['‘', '’'], "'").replace(['“', '”'], "\"")
}

/// A UTF-16 unit without its typography, as `loose` compares.
fn plain(u: u16) -> u16 {
    match u {
        0x00a0 => 0x20,
        0x2018 | 0x2019 => 0x27,
        0x201c | 0x201d => 0x22,
        _ => u,
    }
}

/// How far an app's selection is from its text's offsets, told by what a window around the words read when selected:
/// `near` was selected from `from` on, the words are at `[start, end)` of `live`. An emoji or a mention can count
/// differently in each. Of several places that read the same, the one with the same text around it; None when there is
/// none, or no telling which.
#[allow(dead_code)]
pub(crate) fn shift_in(live: &str, start: usize, end: usize, near: &str, from: usize) -> Option<isize> {
    let units = |s: &str| s.encode_utf16().map(plain).collect::<Vec<u16>>();
    let (live, near) = (units(live), units(near));
    let want = live.get(start..end).filter(|w| !w.is_empty())?;
    let around = |at: usize| {
        let before = near[..at].iter().rev().zip(live[..start].iter().rev()).take(12).take_while(|(a, b)| a == b).count();
        let after = near[at + want.len()..].iter().zip(&live[end..]).take(12).take_while(|(a, b)| a == b).count();
        before + after
    };
    let mut places: Vec<(usize, usize)> = (0..=near.len().checked_sub(want.len())?).filter(|&a| near[a..a + want.len()] == *want).map(|a| (around(a), a)).collect();
    places.sort_by_key(|p| std::cmp::Reverse(p.0));
    match places.as_slice() {
        [(a, _), (b, _), ..] if a == b => None,
        [(_, at), ..] => Some((from + at) as isize - start as isize),
        [] => None,
    }
}

/// A change to a field: `[start, end)` of its text, which reads as the first string, becomes the second.
pub type Edit = (usize, usize, String, String);

/// The invisible character rich editors (Quill: Slack) keep around a mention.
const GUARD: char = '\u{feff}';

/// What to write to turn `old` into `new`, first to last: only the words that differ, so what the text alone doesn't
/// tell (a mention, a link, an empty line) stays as it is in the field. Changes a few plain words apart are one.
/// A `GUARD` missing from `new` isn't a change: a model's answer doesn't have them.
#[allow(dead_code)]
pub(crate) fn changes(old: &str, new: &str) -> Vec<Edit> {
    // Words, runs of spaces, and each line break or guard on its own.
    fn tokens(s: &str) -> Vec<&str> {
        let kind = |c: char| if c == '\n' || c == '\r' || c == GUARD { 0 } else if c.is_whitespace() { 1 } else { 2 };
        let (mut out, mut from, mut last) = (Vec::new(), 0, None);
        for (i, c) in s.char_indices() {
            if last.is_some_and(|l| l != kind(c) || l == 0) {
                out.push(&s[from..i]);
                from = i;
            }
            last = Some(kind(c));
        }
        if from < s.len() {
            out.push(&s[from..]);
        }
        out
    }
    let guard = |t: &str| t.starts_with(GUARD);
    let blank = |t: &str| t.trim().is_empty();
    // Never written over just for being next to a change.
    let fixed = |t: &str| t.starts_with(['\n', '\r', GUARD, '@']) || t.contains("://");
    let a = tokens(old);
    let b: Vec<&str> = tokens(new).into_iter().filter(|t| !guard(t)).collect();
    // The tokens of `a` that count, by index.
    let real: Vec<usize> = (0..a.len()).filter(|&i| !guard(a[i])).collect();
    let (n, m) = (real.len(), b.len());
    // The longest common subsequence, from the end.
    let mut lcs = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            lcs[at(i, j)] = if a[real[i]] == b[j] { lcs[at(i + 1, j + 1)] + 1 } else { lcs[at(i + 1, j)].max(lcs[at(i, j + 1)]) };
        }
    }
    // Differing spans, as (from, to) in `real` and in `b`.
    let mut spans: Vec<[usize; 4]> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[real[i]] == b[j] {
            (i, j) = (i + 1, j + 1);
            continue;
        }
        let (i0, j0) = (i, j);
        while (i < n || j < m) && !(i < n && j < m && a[real[i]] == b[j]) {
            if j >= m || (i < n && lcs[at(i + 1, j)] >= lcs[at(i, j + 1)]) { i += 1 } else { j += 1 }
        }
        spans.push([i0, i, j0, j]);
    }
    let plain = |from: usize, to: usize| {
        // Guards between two tokens count too: the span would write over them.
        (from..to).all(|k| !fixed(a[real[k]])) && (from == 0 || to >= n || (real[from - 1]..real[to]).all(|k| !guard(a[k])))
    };
    let mut joined: Vec<[usize; 4]> = Vec::new();
    for s in spans {
        match joined.last_mut() {
            Some(l) if s[0] - l[1] <= 7 && plain(l[1], s[0]) => (l[1], l[3]) = (s[1], s[3]),
            _ => joined.push(s),
        }
    }
    // Nothing to select, nothing to write, or spaces at an edge (editors drop them on paste): a word next to it comes
    // along, when there is one that can.
    let count = joined.len();
    for k in 0..count {
        let (low, high) = (if k == 0 { 0 } else { joined[k - 1][1] }, if k + 1 == count { n } else { joined[k + 1][0] });
        let s = &mut joined[k];
        let empty = |s: &[usize; 4]| s[0] == s[1] || s[2] == s[3];
        let next_to = |x: usize| real[x] + 1 == real[x + 1];
        // Each edge grows its own way, until it is a word.
        while s[0] > low && !fixed(a[real[s[0] - 1]]) && (s[0] >= n || next_to(s[0] - 1))
            && (empty(s) || blank(a[real[s[0]]]) || blank(b[s[2]]))
        {
            (s[0], s[2]) = (s[0] - 1, s[2] - 1);
        }
        while s[1] < high && !fixed(a[real[s[1]]]) && (s[1] == 0 || next_to(s[1] - 1))
            && (empty(s) || blank(a[real[s[1] - 1]]) || blank(b[s[3] - 1]))
        {
            (s[1], s[3]) = (s[1] + 1, s[3] + 1);
        }
        // A space both have at an edge (it grew up to a mention) is left alone.
        while s[1] - s[0] > 1 && s[3] - s[2] > 1 && a[real[s[0]]] == b[s[2]] && blank(b[s[2]]) {
            (s[0], s[2]) = (s[0] + 1, s[2] + 1);
        }
        while s[1] - s[0] > 1 && s[3] - s[2] > 1 && a[real[s[1] - 1]] == b[s[3] - 1] && blank(b[s[3] - 1]) {
            (s[1], s[3]) = (s[1] - 1, s[3] - 1);
        }
    }
    let mut starts = vec![0];
    for t in &a {
        starts.push(starts[starts.len() - 1] + t.encode_utf16().count());
    }
    joined.into_iter().map(|[i0, i1, j0, j1]| {
        let (from, to) = if i0 < i1 { (real[i0], real[i1 - 1] + 1) } else { let x = real.get(i0).copied().unwrap_or(a.len()); (x, x) };
        (starts[from], starts[to], a[from..to].concat(), b[j0..j1].concat())
    }).collect()
}

/// The edits (by index, in the text's order) that can be written at once: those inside one piece of the text, with
/// nothing but plain words between them. Across pieces there may be a mention, a link, a line break, that writing over
/// would flatten.
fn grouped(text: &str, edits: &[Edit], pieces: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let piece = |e: &Edit| {
        let there = units.get(e.0..e.1).is_some_and(|u| u.iter().copied().eq(e.2.encode_utf16()));
        pieces.iter().position(|(at, len)| there && e.0 >= *at && e.1 <= at + len)
    };
    let mut order: Vec<usize> = (0..edits.len()).collect();
    order.sort_by_key(|&n| edits[n].0);
    let mut out: Vec<Vec<usize>> = Vec::new();
    for n in order {
        match out.last_mut() {
            Some(g) if piece(&edits[n]).is_some() && piece(&edits[g[0]]) == piece(&edits[n]) && edits[g[g.len() - 1]].1 <= edits[n].0 => g.push(n),
            _ => out.push(vec![n]),
        }
    }
    out
}

/// Several edits of one piece as a single one.
fn merged(text: &str, edits: &[&Edit]) -> Edit {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (start, end) = (edits[0].0, edits[edits.len() - 1].1);
    let (mut with, mut at) = (Vec::new(), start);
    for e in edits {
        with.extend_from_slice(&units[at..e.0]);
        with.extend(e.3.encode_utf16());
        at = e.1;
    }
    (start, end, String::from_utf16_lossy(&units[start..end]), String::from_utf16_lossy(&with))
}

/// Where a caret at `at` is once `edits` are written: after the fix, when it was inside the words.
fn caret_after(at: usize, edits: &[&Edit]) -> usize {
    edits.iter().fold(at as isize, |c, (start, end, _, with)| {
        let len = with.encode_utf16().count();
        if *end <= at { c + len as isize - (end - start) as isize } else if *start < at { c + (start + len) as isize - at as isize } else { c }
    }).max(0) as usize
}

/// How long an app that takes nothing is insisted on.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(6);

/// Whether an edit is in `text`, where it was to go.
fn landed(text: &str, (start, _, original, with): &Edit) -> bool {
    let units: Vec<u16> = text.encode_utf16().map(plain).collect();
    let reads = |s: &str| units.get(*start..).is_some_and(|u| u.starts_with(&s.encode_utf16().map(plain).collect::<Vec<_>>()));
    // "discuss about" → "discuss": the words as they were also start with the fix.
    reads(with) && !(original.len() > with.len() && reads(original))
}

/// Whether a write that failed had already sent something to the app (pasted, typed, set).
fn sent(why: &str) -> bool {
    ["paste", "typed", "replacesel", "text-operation:true", "selected-text:true", "value:true", "something else"].iter().any(|w| why.contains(w))
}

/// Writes one edit. Tried again only when nothing was sent to the app: a busy one may still take what it was sent, and
/// it would be there twice. That is waited for instead; Err(true) when it never showed, so nothing else can be written.
fn put(el: &Element, e: &Edit) -> Result<(), (bool, String)> {
    let once = || el.replace(e.0, e.1, &e.2, &e.3);
    let why = match once() {
        Err(why) if !sent(&why) => {
            std::thread::sleep(std::time::Duration::from_millis(120));
            match once() {
                Ok(()) => return Ok(()),
                Err(why) => why,
            }
        }
        Err(why) => why,
        Ok(()) => return Ok(()),
    };
    if !sent(&why) {
        return Err((false, why));
    }
    for _ in 0..10 {
        if el.text().is_some_and(|t| landed(&t, e)) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err((true, why))
}

/// Writes `edits` into the field, as few writes as can be, last first so the others keep their place; one that isn't
/// taken doesn't stop the others. The caret goes back to where the person had it, unless they typed meanwhile. What
/// became of each, in the order given.
pub fn apply(el: &Element, edits: &[Edit]) -> Vec<Result<(), String>> {
    let mut out: Vec<Result<(), String>> = edits.iter().map(|_| Err("no text".into())).collect();
    let Some(before) = el.text() else { return out };
    let caret = el.caret();
    let pieces = if edits.len() > 1 { el.pieces() } else { Vec::new() };
    let until = std::time::Instant::now() + PATIENCE;
    let mut stop: Option<String> = None;
    for group in grouped(&before, edits, &pieces).into_iter().rev() {
        if group.len() > 1 && stop.is_none() {
            let (start, end, original, with) = merged(&before, &group.iter().map(|&n| &edits[n]).collect::<Vec<_>>());
            match put(el, &(start, end, original, with)) {
                Ok(()) => {
                    group.iter().for_each(|&n| out[n] = Ok(()));
                    continue;
                }
                Err((true, why)) => stop = Some(why),
                Err(_) => {}
            }
        }
        for &n in group.iter().rev() {
            if std::time::Instant::now() > until {
                stop.get_or_insert_with(|| "the app is too slow".into());
            }
            if let Some(why) = &stop {
                out[n] = Err(why.clone());
                continue;
            }
            out[n] = put(el, &edits[n]).map_err(|(lost, why)| {
                if lost {
                    stop = Some(why.clone());
                }
                why
            });
        }
    }
    let written: Vec<&Edit> = edits.iter().zip(&out).filter(|(_, r)| r.is_ok()).map(|(e, _)| e).collect();
    // (Nothing written: the words may have been left selected, and the next key would erase them.)
    if let Some(at) = caret {
        let mut want: Vec<u16> = before.encode_utf16().collect();
        let mut last_first = written.clone();
        last_first.sort_by_key(|e| std::cmp::Reverse(e.0));
        for (start, end, _, with) in last_first {
            if *end <= want.len() {
                want.splice(*start..*end, with.encode_utf16());
            }
        }
        if el.text().is_some_and(|t| loose(&t).trim_end() == loose(&String::from_utf16_lossy(&want)).trim_end()) {
            el.caret_to(caret_after(at, &written));
        }
    }
    out
}

/// Where the words to replace are in the field's text now (UTF-16 offsets): `[start, end)` if they are still there,
/// else the place they are found nearest to it (the text moved: something was typed before them). None when they are
/// gone: then nothing is written.
pub fn relocate(live: &str, start: usize, end: usize, original: &str) -> Option<(usize, usize)> {
    let units: Vec<u16> = live.encode_utf16().collect();
    let want: Vec<u16> = original.encode_utf16().collect();
    let holds = |a: usize| a + want.len() <= units.len() && units[a..a + want.len()].iter().zip(&want).all(|(x, y)| plain(*x) == plain(*y));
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
    fn fixes_of_one_piece_are_written_at_once() {
        let text = "I'm agree with teh plan @Ana it depend of you";
        let e = |from: &str, to: &str| { let s = text.find(from).unwrap(); (s, s + from.len(), from.to_string(), to.to_string()) };
        let edits = [e("depend of", "depends on"), e("I'm agree", "I agree"), e("teh", "the")];
        let pieces = [(0, 24), (24, 4), (28, 17)];
        assert_eq!(grouped(text, &edits, &pieces), vec![vec![1, 2], vec![0]], "not over the mention");
        assert_eq!(merged(text, &[&edits[1], &edits[2]]), (0, 18, "I'm agree with teh".into(), "I agree with the".into()));
        assert_eq!(grouped(text, &edits, &[]).len(), 3, "an app that tells no pieces: one by one");
        let all: Vec<&Edit> = edits.iter().collect();
        assert_eq!(caret_after(text.len(), &all), text.len() - 2 + 1);
        assert_eq!((caret_after(0, &all), caret_after(12, &all)), (0, 10));
    }

    #[test]
    fn a_change_that_came_late_is_not_written_twice() {
        let e = |original: &str, with: &str| (3, 3 + original.len(), original.to_string(), with.to_string());
        assert!(landed("We discuss it", &e("discuss about", "discuss")));
        assert!(!landed("We discuss about it", &e("discuss about", "discuss")));
        assert!(landed("We explain it to me", &e("explain", "explain it to")));
        assert!(!landed("We explain me", &e("explain", "explain it to")));
    }

    #[test]
    fn a_selection_that_counts_an_emoji_otherwise() {
        // The app's text has the emoji's name; its selection counts it as one character.
        let live = "ok :smile: teh plan and teh end";
        assert_eq!(shift_in(live, 11, 14, "k _ teh plan and teh end", 1), Some(-6));
        assert_eq!(shift_in(live, 24, 27, "k _ teh plan and teh end", 1), Some(-6), "the second one, by what is around it");
        assert_eq!(shift_in("teh teh", 0, 3, "nothing", 0), None);
        assert_eq!(relocate("I'm\u{a0}in", 0, 6, "I'm in"), Some((0, 6)));
    }

    /// Writes them last to first, as a field is written.
    fn written(old: &str, new: &str) -> (Vec<(String, String)>, String) {
        let all = changes(old, new);
        let mut u: Vec<u16> = old.encode_utf16().collect();
        for c in all.iter().rev() {
            assert_eq!(String::from_utf16_lossy(&u[c.0..c.1]), c.2);
            u.splice(c.0..c.1, c.3.encode_utf16());
        }
        (all.into_iter().map(|c| (c.2, c.3)).collect(), String::from_utf16_lossy(&u))
    }

    #[test]
    fn a_version_changes_only_its_own_words() {
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        let old = "https://x.dev/a?b=c\n\u{feff}@Ana Lima\u{feff} \u{feff}@Rui Costa\u{feff} \nTake a look, it depend of you";
        // As a model answers: no guards.
        let (all, now) = written(old, "https://x.dev/a?b=c\n@Ana Lima @Rui Costa \nTake a look, it depends on you");
        assert_eq!(all, [pair("depend of", "depends on")]);
        assert_eq!(now, old.replace("depend of", "depends on"));
        assert_eq!(written("same", "same").0, []);
        assert_eq!(written("a b c", "a c").0, [pair("a b c", "a c")], "never nothing to write");
        assert_eq!(written("a c", "a b c").0, [pair("a c", "a b c")], "never nothing to select");
        assert_eq!(written("think about something like", "think about doing something like").0, [pair("about something", "about doing something")], "no spaces at its edges");
        assert_eq!(written("hi \u{feff}@Al\u{feff} are you", "hi @Al how are you").0, [pair("are", "how are")], "a mention isn't touched");
    }

    #[test]
    fn a_version_reads_as_asked_once_written() {
        let words = ["a", "b", "it’s", "😀", " ", " ", " ", "\n", "@Al", "https://x.dev"];
        let mut seed = 7u32;
        let mut text = |guards: bool| {
            let mut s = String::new();
            for _ in 0..14 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let w = words[(seed >> 16) as usize % words.len()];
                if guards && w == "@Al" { s.push_str("\u{feff}@Al\u{feff}") } else { s.push_str(w) }
            }
            s
        };
        for _ in 0..5000 {
            let (old, new) = (text(true), text(false));
            assert_eq!(written(&old, &new).1.replace(GUARD, ""), new, "{old:?}");
        }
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
        pub fn bounds_all(&self, _text: &str, _ranges: &[(usize, usize)]) -> Option<Vec<Vec<Rect>>> { None }
        pub fn pieces(&self) -> Vec<(usize, usize)> { Vec::new() }
        pub fn caret(&self) -> Option<usize> { None }
        pub fn replace(&self, _start: usize, _end: usize, _original: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn replace_quietly(&self, _start: usize, _end: usize, _original: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn replace_all(&self, _current: &str, _with: &str) -> Result<(), String> { Err("not a Mac".into()) }
        pub fn set_text(&self, _text: &str) -> Result<(), String> { Err("not a Mac".into()) }
    }
}
#[cfg(not(any(target_os = "macos", windows)))]
pub use other::*;
