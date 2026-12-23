//! The state of the text field being written in, without any OS: the issues the server found, kept on their words as
//! the text changes; when a pause in typing calls for a check; and when the text was sent (the field emptied).
pub mod dictionary;
pub mod site;
pub mod text;

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use text::{Edit, alike, diff, in_word, len16, remap, sentence, slice16, words};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    #[default]
    None,
    Revealed,
    Accepted,
    Dismissed,
}

/// An issue as the API returns it (CheckResult.issues), plus what the writer did with it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub start: usize,
    pub end: usize,
    pub original: String,
    pub fix: String,
    pub category: String,
    pub severity: String,
    pub hint: String,
    pub explanation: String,
    #[serde(default)]
    pub action: Action,
    /// Fixed without being asked (the "fix it for me" mode): shown, so it can be undone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// The system's spell checker guessed it: never applied without being asked (it may be a name).
    #[serde(default, skip_serializing)]
    pub guess: bool,
}

impl Issue {
    /// Shown in the text: not dismissed, not applied.
    pub fn open(&self) -> bool {
        matches!(self.action, Action::None | Action::Revealed)
    }
    /// A fix of the size of a slip, that brings no address or handle: what may go in without anyone looking.
    fn small(&self) -> bool {
        let long = |s: &str| s.chars().count();
        long(&self.fix) <= long(&self.original) + 24 && !self.fix.chars().any(|c| "/@".contains(c) && !self.original.contains(c))
    }
    fn same(&self, o: &Issue) -> bool {
        self.original.eq_ignore_ascii_case(&o.original) && self.fix == o.fix
    }
}

/// A text that was sent, for POST /v1/samples. `issues` is None when the last check was not of this exact text: the
/// server checks it then.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sent {
    pub text: String,
    pub issues: Option<Vec<Issue>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Nothing worth checking (empty, a few characters).
    Idle,
    /// Changed since the last check; waiting for a pause.
    Typing,
    Checking,
    /// The issues are of the text as it is.
    Checked,
    Failed,
    /// More than the server takes in one check.
    Long,
}

/// The longest text the server checks (packages/contract: CheckRequest), in UTF-16 units.
const LONGEST: usize = 10_000;

impl Sent {
    /// Only the sentences that hold a mistake, one per line, the issues moved onto them: what "remember only my
    /// mistakes" keeps. None when nothing was found (or the text wasn't checked).
    pub fn only_mistakes(&self) -> Option<Sent> {
        let issues = self.issues.as_ref().filter(|v| !v.is_empty())?;
        let u: Vec<u16> = self.text.encode_utf16().collect();
        // Sentence spans: up to and including . ! ? (followed by a space or the end) or a line break.
        let mut spans = Vec::new();
        let mut start = 0;
        for i in 0..u.len() {
            let end_mark = matches!(u[i], 0x2e | 0x21 | 0x3f) && (i + 1 == u.len() || u[i + 1] == 0x20 || u[i + 1] == 0x0a);
            if end_mark || u[i] == 0x0a {
                spans.push((start, if u[i] == 0x0a { i } else { i + 1 }));
                start = i + 1;
            }
        }
        if start < u.len() {
            spans.push((start, u.len()));
        }
        let mut text: Vec<u16> = Vec::new();
        let mut out = Vec::new();
        for (a, b) in spans {
            let inside: Vec<&Issue> = issues.iter().filter(|i| i.start >= a && i.end <= b).collect();
            if inside.is_empty() {
                continue;
            }
            // Trim the sentence's leading spaces; offsets move with it.
            let lead = u[a..b].iter().take_while(|&&c| c == 0x20).count();
            if !text.is_empty() {
                text.push(0x0a);
            }
            let base = text.len();
            text.extend(&u[a + lead..b]);
            for i in inside {
                let mut j = i.clone();
                j.start = base + i.start - a - lead;
                j.end = base + i.end - a - lead;
                out.push(j);
            }
        }
        Some(Sent { text: String::from_utf16_lossy(&text), issues: Some(out) })
    }
}

pub struct Field {
    text: String,
    issues: Vec<Issue>,
    /// Issues dismissed or applied in this field, so a new check doesn't bring them back.
    settled: Vec<Issue>,
    /// Open issues whose words the writer edited: where they were. When the fix appears there, typed by hand, the
    /// writer fixed it: it is kept as applied, a mistake they made all the same.
    touched: Vec<Issue>,
    /// The text the issues were found in, while it is still the text.
    checked: Option<String>,
    /// The text being checked now, and since when. Another one asked for later takes its place: the answer to the
    /// first is then too late.
    in_flight: Option<(String, Instant)>,
    last_edit: Instant,
    /// The last edit ended a word (a space, a full stop): a shorter pause is enough.
    between_words: bool,
    failed: bool,
    /// Checks of this text that failed in a row, and when to try again.
    tries: usize,
    retry_at: Option<Instant>,
    pub rewrite: Option<String>,
    /// How the checked text sounds to who reads it, in a few words.
    pub tone: Option<String>,
    /// A text this app wrote into the field (a version the writer chose): no new rewrite is offered for it.
    adopted: Option<String>,
    /// Written in another language than the one being learned: not checked, not remembered.
    pub foreign: bool,
    /// How many times the dictionary changed under this text: a version written before isn't for it any more.
    pub dictionary_changes: u32,
    debounce: Duration,
    /// The pause that is enough between words.
    quick: Duration,
}

/// An answer that didn't come in this long never will (the request gave up before).
const PATIENCE: Duration = Duration::from_secs(25);
/// How long after each failure in a row a check is tried again, with no typing.
const RETRY: [Duration; 4] = [Duration::from_secs(2), Duration::from_secs(8), Duration::from_secs(30), Duration::from_secs(120)];
/// What is said of a whole sentence, so it may not hold once the sentence changes.
const OF_THE_SENTENCE: [&str; 5] = ["tone", "clarity", "context", "word_order", "punctuation"];

/// Whether an open issue, now at `[start, end)` of `units`, still stands after edit `e`: not when its word went on
/// ("inform" → "information"), nor when it was about a sentence that is another one now.
fn stands(i: &Issue, start: usize, end: usize, e: Edit, units: &[u16]) -> bool {
    let after = e.at + e.inserted;
    let joined = |at: usize| at > 0 && at < units.len() && in_word(units[at - 1]) && in_word(units[at]);
    if (after == start && joined(start)) || (e.at == end && joined(end)) {
        return false;
    }
    if !OF_THE_SENTENCE.contains(&i.category.as_str()) {
        return true;
    }
    let (from, to) = (sentence(units, start).0, sentence(units, end.saturating_sub(1).max(start)).1);
    let open_ended = to == units.len() && !units.last().is_some_and(|u| matches!(u, 0x2e | 0x21 | 0x3f | 0x0a));
    after < from || e.at > to || (e.at == to && !open_ended)
}

/// The least text worth a check: a couple of words.
const MIN_WORDS: usize = 2;

impl Field {
    pub fn new(text: &str, now: Instant, debounce: Duration) -> Field {
        Field {
            text: text.to_string(), issues: Vec::new(), settled: Vec::new(), touched: Vec::new(), checked: None, in_flight: None,
            last_edit: now, between_words: false, failed: false, tries: 0, retry_at: None, rewrite: None, tone: None, adopted: None, foreign: false,
            dictionary_changes: 0, debounce, quick: debounce,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    pub fn open_issues(&self) -> impl Iterator<Item = (usize, &Issue)> {
        self.issues.iter().enumerate().filter(|(_, i)| i.open())
    }

    pub fn status(&self) -> Status {
        if self.foreign {
            Status::Idle
        } else if len16(&self.text) > LONGEST {
            Status::Long
        } else if self.in_flight.is_some() {
            Status::Checking
        } else if self.checked.as_deref() == Some(self.text.as_str()) {
            Status::Checked
        } else if self.failed {
            // The first failure is tried again at once: nothing to say yet.
            if self.tries < 2 { Status::Checking } else { Status::Failed }
        } else if words(&self.text) < MIN_WORDS {
            Status::Idle
        } else {
            Status::Typing
        }
    }

    /// The field's text now. Returns what was sent when the text was sent: the field emptied right after holding text.
    pub fn update(&mut self, new: &str, now: Instant) -> Option<Sent> {
        if new == self.text {
            return None;
        }
        // The same words, handed back a little differently (or a space at the end): nothing to look at again.
        if !new.trim().is_empty() && alike(&self.text, new) {
            if self.checked.as_deref() == Some(self.text.as_str()) {
                self.checked = Some(new.to_string());
            }
            for i in self.issues.iter_mut().filter(|i| i.open()) {
                if let Some(s) = slice16(new, i.start, i.end) {
                    i.original = s;
                }
            }
            self.text = new.to_string();
            self.last_edit = now;
            self.between_words = true;
            return None;
        }
        if new.trim().is_empty() && words(&self.text) >= MIN_WORDS {
            let sent = self.sent();
            *self = Field::new(new, now, self.debounce);
            return Some(sent);
        }
        let e = diff(&self.text, new);
        let units: Vec<u16> = new.encode_utf16().collect();
        let mut touched = Vec::new();
        self.issues = std::mem::take(&mut self.issues)
            .into_iter()
            .filter_map(|mut i| {
                let Some((s, en)) = remap(e, i.start, i.end) else {
                    // Edited over. An applied fix is kept in `settled` (sent() finds it again); an open one may be
                    // being fixed by hand.
                    if i.open() {
                        touched.push(i);
                    }
                    return None;
                };
                i.start = s;
                i.end = en;
                (!i.open() || stands(&i, s, en, e, &units)).then_some(i)
            })
            .collect();
        self.touched.retain_mut(|i| match remap(e, i.start, i.start) {
            Some((s, _)) => { i.start = s; true }
            None => false,
        });
        self.touched.extend(touched);
        self.text = new.to_string();
        self.fixed_by_hand();
        self.last_edit = now;
        self.between_words = e.inserted > 0 && !in_word(units[e.at + e.inserted - 1]);
        (self.failed, self.tries, self.retry_at) = (false, 0, None);
        if self.checked.as_deref() != Some(new) {
            self.checked = None;
            self.rewrite = None;
            self.tone = None;
        }
        None
    }

    /// Touched issues whose fix now stands where their words were, as a whole word: applied, by hand.
    fn fixed_by_hand(&mut self) {
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let mut i = 0;
        while i < self.touched.len() {
            let t = &self.touched[i];
            let end = t.start + len16(&t.fix);
            let whole = end <= units.len()
                && slice16(&self.text, t.start, end).as_deref() == Some(t.fix.as_str())
                && units.get(end).map_or(true, |&c| !char::from_u32(c as u32).is_some_and(char::is_alphanumeric));
            if whole {
                let mut x = self.touched.remove(i);
                x.end = end;
                x.action = Action::Accepted;
                self.settled.push(x.clone());
                self.issues.push(x);
                self.issues.sort_by_key(|x| x.start);
            } else {
                i += 1;
            }
        }
    }

    /// What was sent, with its issues (accepted ones over their fix) when they are of this text: it was checked as
    /// it is, or the writer acted on some of them (what they did is worth more than a recheck of the rest). Else
    /// None: the server checks it.
    fn sent(&self) -> Sent {
        let fresh = self.checked.as_deref() == Some(self.text.as_str());
        let valid: Vec<Issue> = self
            .issues
            .iter()
            .filter(|i| {
                let want = if i.action == Action::Accepted { &i.fix } else { &i.original };
                slice16(&self.text, i.start, i.end).is_some_and(|s| alike(&s, want))
            })
            .cloned()
            .collect();
        let mut valid = valid;
        // An applied fix the app's text moved under us (an app may hand back the text a little differently): found
        // again where it is, nearest to where it was.
        for x in self.settled.iter().filter(|x| x.action == Action::Accepted) {
            if valid.iter().any(|v| v.same(x)) {
                continue;
            }
            let units: Vec<u16> = self.text.encode_utf16().collect();
            let fix: Vec<u16> = x.fix.encode_utf16().collect();
            let at = (0..=units.len().saturating_sub(fix.len()))
                .filter(|&k| !fix.is_empty() && units[k..].starts_with(&fix))
                .min_by_key(|&k| k.abs_diff(x.start));
            if let Some(k) = at {
                let mut y = x.clone();
                y.start = k;
                y.end = k + fix.len();
                if !valid.iter().any(|v| v.start < y.end && y.start < v.end) {
                    valid.push(y);
                }
            }
        }
        valid.sort_by_key(|i| i.start);
        let acted = valid.iter().any(|i| i.action != Action::None);
        Sent { text: self.text.clone(), issues: (fresh || acted).then_some(valid) }
    }

    /// How long a pause in typing must last before a check: in the middle of a word, and after one.
    pub fn pace(&mut self, debounce: Duration, quick: Duration) {
        (self.debounce, self.quick) = (debounce, quick);
    }

    /// Back in this field after another one: what was asked for meanwhile may have been answered to nobody.
    pub fn resume(&mut self, now: Instant) {
        self.in_flight = None;
        self.last_edit = now.checked_sub(self.debounce).unwrap_or(now);
    }

    /// The text to check, when a pause in typing calls for one. Marks it in flight: a check of an older text still under
    /// way isn't waited for, its answer would be about words that are gone.
    pub fn due(&mut self, now: Instant) -> Option<String> {
        if self.in_flight.as_ref().is_some_and(|(t, at)| alike(t, &self.text) && now.duration_since(*at) < PATIENCE)
            || self.foreign
            || (self.failed && self.retry_at.is_none_or(|at| now < at))
            || self.checked.as_deref() == Some(self.text.as_str())
            || words(&self.text) < MIN_WORDS
            || len16(&self.text) > LONGEST
            || now.duration_since(self.last_edit) < if self.between_words { self.quick } else { self.debounce }
        {
            return None;
        }
        self.in_flight = Some((self.text.clone(), now));
        Some(self.text.clone())
    }

    /// Whether an answer about `of` is still wanted: it is about the text as it is, or the last one asked for.
    fn wants(&self, of: &str) -> bool {
        alike(of, &self.text) || self.in_flight.as_ref().is_some_and(|(t, _)| alike(t, of))
    }

    /// What was found in `of`, on the text as it is: moved with its words, left out when they are gone or it no longer
    /// stands, with what the writer already did about the same mistakes.
    fn placed(&self, of: &str, found: Vec<Issue>) -> Vec<Issue> {
        let same_text = alike(of, &self.text);
        let e = diff(of, &self.text);
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let mut out = Vec::new();
        for mut i in found {
            // A model may flag its own fix and suggest the mistake back ("depend on" → "depend of"): an applied fix
            // stays applied.
            if self.settled.iter().any(|x| x.action == Action::Accepted && x.fix.eq_ignore_ascii_case(&i.original) && x.original.eq_ignore_ascii_case(&i.fix)) {
                continue;
            }
            let at = if same_text { Some((i.start, i.end)) } else { remap(e, i.start, i.end).filter(|&(s, en)| stands(&i, s, en, e, &units)) };
            let Some((s, en)) = at else { continue };
            let Some(now) = slice16(&self.text, s, en).filter(|now| alike(now, &i.original)) else { continue };
            (i.start, i.end, i.original) = (s, en, now);
            if self.settled.iter().any(|x| x.same(&i) && x.action == Action::Dismissed) {
                i.action = Action::Dismissed;
            } else if let Some(prev) = self.issues.iter().find(|x| x.same(&i) && x.start == i.start) {
                i.action = prev.action;
            }
            out.push(i);
        }
        out
    }

    /// Typos the system's spell checker found in `of`, shown while the server is still reading it; its answer takes
    /// their place.
    pub fn typos(&mut self, of: &str, found: Vec<Issue>) {
        if !self.in_flight.as_ref().is_some_and(|(t, _)| alike(t, of)) {
            return;
        }
        for i in self.placed(of, found) {
            if !self.issues.iter().any(|x| i.start < x.end && x.start < i.end) {
                self.issues.push(i);
            }
        }
        self.issues.sort_by_key(|i| i.start);
    }

    /// A check came back for `of` (the text it was asked about, maybe older than the text now): its issues are moved
    /// onto the text as it is, keeping what the writer already did with the same mistakes.
    /// An answer nobody waits for any more (a newer text was asked about) changes nothing.
    pub fn checked(&mut self, of: &str, found: Vec<Issue>, rewrite: Option<String>) {
        if !self.wants(of) {
            return;
        }
        self.in_flight = None;
        (self.failed, self.tries, self.retry_at) = (false, 0, None);
        let mut next = self.placed(of, found);
        // Applied fixes stay in the record: they are in the text now, as their fix.
        next.extend(self.issues.iter().filter(|i| i.action == Action::Accepted).cloned());
        next.sort_by_key(|i| i.start);
        self.issues = next;
        if alike(of, &self.text) {
            self.checked = Some(self.text.clone());
            self.rewrite = if self.adopted.as_deref().is_some_and(|a| alike(a, of)) { None } else { rewrite };
        }
    }

    /// The dictionary is now `terms`: open issues that would change one go (they were no mistakes), and the text is
    /// checked again as it is, a check under way for the old dictionary forgotten.
    pub fn dictionary(&mut self, terms: &[String]) {
        let text = &self.text;
        self.issues.retain(|i| !i.open() || !dictionary::alters(text, i, terms));
        self.in_flight = None;
        self.checked = None;
        self.rewrite = None;
        self.tone = None;
        self.failed = false;
        self.dictionary_changes += 1;
    }

    /// The writer chose a version of the whole text and it is in the field now.
    pub fn adopt(&mut self, text: &str, now: Instant) {
        self.update(text, now);
        self.adopted = Some(text.to_string());
    }

    /// Whether a check that failed will be tried again by itself.
    pub fn retrying(&self) -> bool {
        self.failed && self.retry_at.is_some()
    }

    /// Checks again a text whose check failed, asked by the person.
    pub fn try_again(&mut self, now: Instant) -> bool {
        if self.failed {
            self.retry_at = Some(now);
        }
        self.failed
    }

    /// The check of `of` failed: tried again by itself, later each time, a few times (each counts in the day's quota);
    /// not when it can't help (`again`).
    pub fn check_failed(&mut self, of: &str, now: Instant, again: bool) {
        if !self.wants(of) || self.checked.as_deref() == Some(self.text.as_str()) {
            return;
        }
        self.in_flight = None;
        self.failed = true;
        self.retry_at = RETRY.get(self.tries).filter(|_| again).map(|wait| now + *wait);
        self.tries = if again { self.tries + 1 } else { RETRY.len() };
    }

    /// The issue at a UTF-16 offset (the caret), if one is open there.
    pub fn issue_at(&self, offset: usize) -> Option<usize> {
        self.open_issues().find(|(_, i)| offset >= i.start && offset <= i.end).map(|(n, _)| n)
    }

    pub fn reveal(&mut self, n: usize) {
        if let Some(i) = self.issues.get_mut(n) {
            if i.action == Action::None {
                i.action = Action::Revealed;
            }
        }
    }

    pub fn dismiss(&mut self, n: usize) {
        if let Some(i) = self.issues.get_mut(n) {
            i.action = Action::Dismissed;
            self.settled.push(i.clone());
        }
    }

    /// Applies an issue's fix to the text here (the caller writes the same into the app): returns the span to
    /// replace, in the text as it was, and the replacement. The other issues move with it.
    /// What applying issue `n` writes, without applying it here yet: (start, end, original, fix) in the text as last
    /// read. The field is written first; `accept` follows once it took the change.
    pub fn fix_of(&self, n: usize) -> Option<(usize, usize, String, String)> {
        let i = self.issues.get(n)?;
        (i.open() && slice16(&self.text, i.start, i.end).as_deref() == Some(i.original.as_str())).then(|| (i.start, i.end, i.original.clone(), i.fix.clone()))
    }

    pub fn accept(&mut self, n: usize) -> Option<(usize, usize, String)> {
        let (start, end, _, fix) = self.fix_of(n)?;
        self.swap(n, &fix, Action::Accepted)?;
        self.settled.push(self.issues[n].clone());
        Some((start, end, fix))
    }

    /// Open issues, and the ones fixed by themselves whose fix is still there: what is marked in the field.
    pub fn marked(&self) -> impl Iterator<Item = (usize, &Issue)> {
        self.issues.iter().enumerate().filter(|(n, i)| i.open() || self.undo_of(*n).is_some())
    }

    /// The next issue to fix without being asked: plainly wrong, and not a matter of tone or of what others wrote. Not one
    /// the writer already took back (with the card or the app's own undo), nor the words the caret is still on.
    pub fn next_auto(&self, caret: usize) -> Option<usize> {
        if self.status() != Status::Checked {
            return None;
        }
        self.open_issues().find(|(n, i)| i.severity == "error" && i.category != "tone" && i.category != "context" && !i.guess && i.small()
                && !(i.start <= caret && caret <= i.end) && !self.settled.iter().any(|x| x.auto && x.same(i)) && self.fix_of(*n).is_some()).map(|(n, _)| n)
    }

    /// The issue at `[start, end)` whose fix is `fix`, wherever it is listed now: an answer that came meanwhile may have
    /// listed them anew.
    pub fn at(&self, start: usize, end: usize, fix: &str) -> Option<usize> {
        self.issues.iter().position(|i| (i.start, i.end) == (start, end) && i.fix == fix)
    }

    /// Issue `n` was fixed without being asked.
    pub fn accept_auto(&mut self, n: usize) {
        if self.accept(n).is_some() {
            self.issues[n].auto = true;
            if let Some(x) = self.settled.last_mut() {
                x.auto = true;
            }
        }
    }

    /// What undoing an automatic fix writes: (start, end, the fix there now, the words as they were).
    pub fn undo_of(&self, n: usize) -> Option<(usize, usize, String, String)> {
        let i = self.issues.get(n)?;
        (i.auto && i.action == Action::Accepted && slice16(&self.text, i.start, i.end).is_some_and(|s| alike(&s, &i.fix))).then(|| (i.start, i.end, i.fix.clone(), i.original.clone()))
    }

    /// Undone: the writer's words are back, and aren't marked again.
    pub fn undo(&mut self, n: usize) -> Option<()> {
        let (_, _, _, original) = self.undo_of(n)?;
        self.swap(n, &original, Action::Dismissed)?;
        let i = self.issues[n].clone();
        self.settled.retain(|x| !x.same(&i));
        self.settled.push(i);
        Some(())
    }

    /// Puts `with` in place of issue `n`'s words, and moves the others.
    fn swap(&mut self, n: usize, with: &str, action: Action) -> Option<()> {
        let i = self.issues.get(n)?.clone();
        let units: Vec<u16> = self.text.encode_utf16().collect();
        let mut out: Vec<u16> = units[..i.start].to_vec();
        out.extend(with.encode_utf16());
        out.extend(&units[i.end..]);
        let new = String::from_utf16(&out).ok()?;
        let shift = len16(with) as isize - (i.end - i.start) as isize;
        let was_checked = self.checked.as_deref() == Some(self.text.as_str());
        for (k, x) in self.issues.iter_mut().enumerate() {
            if k == n {
                x.action = action;
                x.end = x.start + len16(with);
            } else if x.start >= i.end {
                x.start = (x.start as isize + shift) as usize;
                x.end = (x.end as isize + shift) as usize;
            }
        }
        self.text = new.clone();
        // An applied fix doesn't make the text unchecked: the rest of it was checked.
        if was_checked {
            self.checked = Some(new);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn issue(text: &str, original: &str, fix: &str) -> Issue {
        let at = text.find(original).unwrap();
        let start = len16(&text[..at]);
        Issue {
            start, end: start + len16(original), original: original.into(), fix: fix.into(), category: "preposition".into(),
            severity: "error".into(), hint: "h".into(), explanation: "e".into(), action: Action::None, auto: false, guess: false,
        }
    }

    #[test]
    fn a_text_longer_than_the_server_takes_is_not_sent() {
        let t0 = Instant::now();
        let mut f = Field::new("", t0, D);
        f.update(&"word ".repeat(LONGEST / 5 + 1), t0);
        assert_eq!((f.due(t0 + D * 2), f.status()), (None, Status::Long));
        f.update(&"word ".repeat(LONGEST / 5), t0);
        assert!(f.due(t0 + D * 2).is_some(), "the longest one it takes");
    }

    #[test]
    fn fixed_by_itself_and_undone() {
        let t0 = Instant::now();
        let text = "I'm agree, it depends of you. Ana asked for Friday.";
        let mut f = Field::new(text, t0, Duration::ZERO);
        f.due(t0).unwrap();
        let mut context = issue(text, "Friday", "Thursday");
        context.category = "context".into();
        let mut soft = issue(text, "asked for", "requested");
        soft.severity = "suggestion".into();
        f.checked(text, vec![issue(text, "I'm agree", "I agree"), issue(text, "depends of", "depends on"), soft, context], None);
        while let Some(n) = f.next_auto(usize::MAX) {
            f.accept_auto(n);
        }
        assert_eq!(f.text(), "I agree, it depends on you. Ana asked for Friday.", "what is plainly wrong, and nothing else");
        assert_eq!(f.marked().count(), 4, "the fixed ones stay marked");
        f.undo(0).unwrap();
        assert_eq!(f.text(), "I'm agree, it depends on you. Ana asked for Friday.");
        let i = &f.issues()[1];
        assert_eq!(slice16(f.text(), i.start, i.end).as_deref(), Some("depends on"));
        assert!(f.next_auto(usize::MAX).is_none() && f.undo(0).is_none(), "not fixed again");
        // Checked again: the words put back stay unmarked.
        let now = f.text().to_string();
        f.checked(&now.clone(), vec![issue(&now, "I'm agree", "I agree")], None);
        assert_eq!(f.open_issues().count(), 0);
    }

    #[test]
    fn by_itself_it_respects_the_caret_and_the_apps_own_undo() {
        let t0 = Instant::now();
        let text = "It depends of you and me";
        let mut f = Field::new(text, t0, Duration::ZERO);
        f.due(t0).unwrap();
        f.checked(text, vec![issue(text, "depends of", "depends on")], None);
        assert!(f.next_auto(13).is_none(), "still writing there");
        f.accept_auto(f.next_auto(24).unwrap());
        // ⌘Z: the app puts the words back; the check finds them again.
        f.update(text, t0);
        f.due(t0).unwrap();
        f.checked(text, vec![issue(text, "depends of", "depends on")], None);
        assert_eq!((f.open_issues().count(), f.next_auto(24)), (1, None), "marked, and left as the writer wants it");
        let mut far = issue(text, "you", "you, see https://example.com");
        far.category = "grammar".into();
        assert!(!far.small());
    }

    const D: Duration = Duration::from_millis(1000);

    #[test]
    fn a_new_dictionary_drops_its_terms_and_checks_again() {
        let t0 = Instant::now();
        let text = "The hompp will depend of it";
        let mut f = Field::new(text, t0, D);
        assert!(f.due(t0 + D).is_some());
        f.checked(text, vec![issue(text, "hompp", "homepage"), issue(text, "depend of", "depend on")], Some("x".into()));
        f.reveal(1);
        f.dictionary(&["Hompp".into()]);
        assert_eq!(f.open_issues().map(|(_, i)| i.original.as_str()).collect::<Vec<_>>(), ["depend of"]);
        assert!(f.rewrite.is_none());
        assert_eq!(f.due(t0 + D).as_deref(), Some(text), "checked again with no typing");
        f.checked(text, vec![issue(text, "depend of", "depend on")], None);
        assert_eq!(f.issues()[0].action, Action::Revealed);
        // Removed: marked again.
        f.dictionary(&[]);
        assert!(f.due(t0 + D).is_some());
        f.checked(text, vec![issue(text, "hompp", "homepage")], None);
        assert_eq!(f.open_issues().count(), 1);
    }

    #[test]
    fn a_newer_text_is_checked_at_once_and_the_older_answer_is_dropped() {
        let t0 = Instant::now();
        let old = "It will depend of the review";
        let mut f = Field::new(old, t0, D);
        assert!(f.due(t0 + D).is_some());
        let new = "It will rely on the review, I'm agree";
        f.update(new, t0 + D);
        assert_eq!(f.due(t0 + D * 2).as_deref(), Some(new), "not after the first answer");
        f.checked(old, vec![issue(old, "review", "reviews")], None);
        assert!(f.issues().is_empty(), "too late");
        assert_eq!(f.status(), Status::Checking);
        f.checked(new, vec![issue(new, "I'm agree", "I agree")], None);
        assert_eq!((f.open_issues().count(), f.status()), (1, Status::Checked));
        f.checked(old, vec![issue(old, "review", "reviews")], None);
        assert_eq!(f.issues()[0].original, "I'm agree", "nor after the newer one");
        // An answer that never came doesn't hold the next one back.
        f.update("It will rely on the review, I'm agree too", t0 + D * 3);
        assert!(f.due(t0 + D * 4).is_some());
        assert!(f.due(t0 + D * 5).is_none());
        assert!(f.due(t0 + D * 4 + PATIENCE).is_some());
    }

    #[test]
    fn a_failed_check_is_tried_again_by_itself() {
        let t0 = Instant::now();
        let text = "It will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.check_failed(text, t0 + D, true);
        assert_eq!(f.status(), Status::Checking, "one failure isn't worth a word");
        assert_eq!(f.due(t0 + D), None);
        assert!(f.due(t0 + D + RETRY[0]).is_some());
        f.check_failed(text, t0 + D * 4, true);
        assert_eq!(f.status(), Status::Failed);
        assert_eq!(f.due(t0 + D * 4 + RETRY[0]), None, "later each time");
        assert!(f.due(t0 + D * 4 + RETRY[1]).is_some());
        let far = t0 + RETRY[3] * 100;
        for _ in 0..3 {
            f.due(far).unwrap();
            f.check_failed(text, t0, true);
        }
        assert_eq!((f.due(far), f.retrying()), (None, false), "not for ever: each counts in the day's quota");
        assert!(f.try_again(far) && f.due(far).is_some(), "asked by the person");
        f.check_failed(text, far, false);
        assert_eq!((f.status(), f.due(far)), (Status::Failed, None));
        f.update("It will depend of the reviews", far);
        assert!(f.due(far + D).is_some());
        f.checked("It will depend of the reviews", vec![], None);
        assert_eq!(f.status(), Status::Checked);
    }

    #[test]
    fn a_word_that_goes_on_and_a_sentence_that_changes_lose_their_marks() {
        let t0 = Instant::now();
        let text = "Where is it? I need the inform";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        let mut tone = issue(text, "Where is it?", "Could you look?");
        tone.category = "tone".into();
        f.checked(text, vec![tone, issue(text, "inform", "info")], None);
        f.update("Where is it? I need the information", t0 + D);
        assert_eq!(f.open_issues().map(|(_, i)| i.category.as_str()).collect::<Vec<_>>(), ["tone"], "the word went on; the other sentence is as it was");
        f.update("Where is it now? I need the information", t0 + D);
        assert_eq!(f.open_issues().count(), 0);
        // A word after it leaves a mistake marked.
        let mut g = Field::new("it will depend of", t0, D);
        g.due(t0 + D).unwrap();
        g.checked("it will depend of", vec![issue("it will depend of", "depend of", "depend on")], None);
        g.update("it will depend of you", t0 + D);
        assert_eq!(g.open_issues().count(), 1);
    }

    #[test]
    fn the_same_words_told_differently_are_no_edit() {
        let t0 = Instant::now();
        let text = "it's fine, I'm agree and it will depend of you";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "I'm agree", "I agree"), issue(text, "depend of", "depend on")], None);
        f.accept(0).unwrap();
        f.update("it’s fine, I agree and it will depend\u{a0}of you \n", t0 + D);
        assert_eq!((f.status(), f.open_issues().count()), (Status::Checked, 1));
        assert_eq!(f.due(t0 + D * 9), None);
        assert_eq!(f.fix_of(1).unwrap().2, "depend\u{a0}of", "the words as the field has them now");
    }

    #[test]
    fn a_shorter_pause_is_enough_after_a_word() {
        let t0 = Instant::now();
        let mut f = Field::new("", t0, D);
        f.pace(D, D / 2);
        f.update("it will dep", t0);
        assert_eq!(f.due(t0 + D / 2), None);
        f.update("it will depend. ", t0);
        assert!(f.due(t0 + D / 2).is_some());
    }

    #[test]
    fn typos_show_before_the_answer_which_takes_their_place() {
        let t0 = Instant::now();
        let text = "teh plan will depend of you";
        let mut f = Field::new(text, t0, D);
        f.typos(text, vec![issue(text, "teh", "the")]);
        assert!(f.issues().is_empty(), "nothing was asked");
        f.due(t0 + D).unwrap();
        f.typos(text, vec![issue(text, "teh", "the")]);
        assert_eq!((f.open_issues().count(), f.status()), (1, Status::Checking));
        f.checked(text, vec![issue(text, "teh", "the"), issue(text, "depend of", "depend on")], None);
        assert_eq!(f.open_issues().count(), 2);
    }

    #[test]
    fn checks_after_a_pause_only() {
        let t0 = Instant::now();
        let mut f = Field::new("", t0, D);
        f.update("It will", t0);
        assert_eq!(f.due(t0 + Duration::from_millis(500)), None);
        f.update("It will depend of", t0 + Duration::from_millis(600));
        assert_eq!(f.due(t0 + Duration::from_millis(1200)), None);
        assert_eq!(f.due(t0 + Duration::from_millis(1700)).as_deref(), Some("It will depend of"));
        assert_eq!(f.status(), Status::Checking);
        assert_eq!(f.due(t0 + Duration::from_millis(3000)), None, "one at a time");
    }

    #[test]
    fn issues_follow_their_words_and_late_results_are_moved() {
        let t0 = Instant::now();
        let text = "It will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        // typed more at the start while the check was out
        f.update("So, it will depend of the review", t0 + D);
        f.checked(text, vec![issue(text, "depend of", "depend on")], None);
        let i = &f.issues()[0];
        assert_eq!(slice16(f.text(), i.start, i.end).as_deref(), Some("depend of"));
        assert_eq!(f.status(), Status::Typing, "the new text still needs a check");
        // fixing the mistake by hand: kept, as applied
        f.update("So, it will depend  the review", t0 + D * 2);
        assert!(f.issues().is_empty(), "half-way: nothing to draw");
        f.update("So, it will depend o the review", t0 + D * 2);
        f.update("So, it will depend on the review", t0 + D * 2);
        assert_eq!(f.issues().len(), 1);
        assert_eq!(f.issues()[0].action, Action::Accepted);
        assert_eq!(f.open_issues().count(), 0);
        let sent = f.update("", t0 + D * 3).unwrap();
        let i = &sent.issues.expect("the writer acted")[0];
        assert_eq!(slice16(&sent.text, i.start, i.end).as_deref(), Some("depend on"));
    }

    #[test]
    fn accept_dismiss_reveal_and_send() {
        let t0 = Instant::now();
        let text = "I'm agree, it will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "I'm agree", "I agree"), issue(text, "depend of", "depend on")], Some("x".into()));
        f.reveal(1);
        let (s, e, fix) = f.accept(0).unwrap();
        assert_eq!((s, e, fix.as_str()), (0, 9, "I agree"));
        assert_eq!(f.text(), "I agree, it will depend of the review");
        assert_eq!(f.status(), Status::Checked);
        // the app's text arrives, the same as predicted: nothing changes
        assert_eq!(f.update("I agree, it will depend of the review", t0 + D), None);
        let sent = f.update("", t0 + D * 2).expect("emptied: sent");
        let issues = sent.issues.expect("checked text");
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].action, Action::Accepted);
        assert_eq!(slice16(&sent.text, issues[0].start, issues[0].end).as_deref(), Some("I agree"));
        assert_eq!(issues[1].action, Action::Revealed);
        assert_eq!(slice16(&sent.text, issues[1].start, issues[1].end).as_deref(), Some("depend of"));
    }

    #[test]
    fn an_applied_fix_survives_the_app_rewriting_the_text() {
        let t0 = Instant::now();
        let text = "Hi team, I'm agree with the plan";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "I'm agree", "I agree")], None);
        f.accept(0).unwrap();
        // the app reports an intermediate text (the selection deleted, then pasted), then the final one
        f.update("Hi team,  with the plan", t0 + D);
        f.update("Hi team, I agree with the plan", t0 + D);
        let sent = f.update("", t0 + D * 2).unwrap();
        let issues = sent.issues.expect("the writer acted");
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].action, Action::Accepted);
        assert_eq!(slice16(&sent.text, issues[0].start, issues[0].end).as_deref(), Some("I agree"));
    }

    #[test]
    fn a_rephrased_mistake_is_not_called_fixed() {
        let t0 = Instant::now();
        let text = "It will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "depend of", "depend on")], None);
        f.update("It will rely on the review", t0 + D);
        assert!(f.issues().is_empty());
    }

    #[test]
    fn dismissed_stays_dismissed_and_unchecked_text_is_sent_without_issues() {
        let t0 = Instant::now();
        let text = "it will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "depend of", "depend on")], None);
        f.dismiss(0);
        assert_eq!(f.open_issues().count(), 0);
        f.update("it will depend of the review today", t0 + D);
        let t2 = f.due(t0 + D * 3).unwrap();
        f.checked(&t2, vec![issue(&t2, "depend of", "depend on")], None);
        assert_eq!(f.open_issues().count(), 0, "a recheck doesn't bring it back");
        f.update("it will depend of the review today!", t0 + D * 4);
        let sent = f.update("", t0 + D * 4).unwrap();
        assert_eq!(sent.issues.map(|v| v.len()), Some(1), "acted on: kept, though the text moved on");
        // nothing acted on and not checked as sent: the server checks it
        let mut g = Field::new("", t0, D);
        g.update("it will depend of the review", t0);
        assert_eq!(g.update("", t0 + D).unwrap().issues, None);
        assert_eq!(f.update("", t0 + D * 5), None);
    }

    #[test]
    fn no_loops_an_applied_fix_stays_and_a_chosen_version_gets_no_new_rewrite() {
        let t0 = Instant::now();
        let text = "it will depend of the review";
        let mut f = Field::new(text, t0, D);
        f.due(t0 + D).unwrap();
        f.checked(text, vec![issue(text, "depend of", "depend on")], None);
        f.accept(0).unwrap();
        let fixed = f.text().to_string();
        f.update(&format!("{fixed}."), t0 + D * 2);
        let t2 = f.due(t0 + D * 4).unwrap();
        f.checked(&t2, vec![issue(&t2, "depend on", "depend of")], Some("it depends on the review.".into()));
        assert_eq!(f.open_issues().count(), 0, "the fix isn't undone");
        f.adopt("It will depend on the review.", t0 + D * 5);
        let t3 = f.due(t0 + D * 7).unwrap();
        f.checked(&t3, vec![], Some("The review will decide.".into()));
        assert_eq!(f.rewrite, None, "no rewrite of a version the writer chose");
    }

    #[test]
    fn only_the_sentences_with_mistakes() {
        let text = "Hi team. It will depend of the review! All good here.\nI’m agree too";
        let sent = Sent { text: text.into(), issues: Some(vec![issue(text, "depend of", "depend on"), issue(text, "I’m agree", "I agree")]) };
        let m = sent.only_mistakes().unwrap();
        assert_eq!(m.text, "It will depend of the review!\nI’m agree too");
        for i in m.issues.unwrap() {
            assert_eq!(slice16(&m.text, i.start, i.end).as_deref(), Some(i.original.as_str()));
        }
        assert_eq!(Sent { text: "fine".into(), issues: Some(vec![]) }.only_mistakes(), None);
        assert_eq!(Sent { text: "unchecked".into(), issues: None }.only_mistakes(), None);
    }

    #[test]
    fn one_word_cleared_is_not_a_send() {
        let t0 = Instant::now();
        let mut f = Field::new("hello", t0, D);
        assert_eq!(f.update("", t0), None);
    }

    /// Random edits, checks (late and current), reveals, fixes, dismissals and sends, with emoji, accents and line
    /// breaks: nothing may panic (debug builds check arithmetic), and every open issue still points at its words.
    #[test]
    fn survives_random_editing() {
        let mut seed = 0x9e3779b97f4a7c15u64;
        let mut rnd = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
        let words = ["depend of", "I'm agree", "the", "review", "😀", "ação", "\n", " ", "tomorow", "teh", "ok", "é"];
        let t0 = Instant::now();
        for round in 0..400 {
            let mut f = Field::new("", t0, D);
            let mut text: Vec<u16> = Vec::new();
            let mut now = t0;
            for _ in 0..60 {
                now += Duration::from_millis(300 + rnd(900) as u64);
                match rnd(9) {
                    0..=3 => {
                        let w: Vec<u16> = words[rnd(words.len())].encode_utf16().collect();
                        let at = rnd(text.len() + 1);
                        // never split a surrogate pair
                        let at = if at > 0 && at < text.len() && (0xDC00..0xE000).contains(&text[at]) { at - 1 } else { at };
                        text.splice(at..at, w);
                    }
                    4 => if !text.is_empty() {
                        let a = rnd(text.len());
                        let b = (a + 1 + rnd(6)).min(text.len());
                        let a = if a > 0 && (0xDC00..0xE000).contains(&text[a]) { a - 1 } else { a };
                        let b = if b < text.len() && (0xDC00..0xE000).contains(&text[b]) { b + 1 } else { b };
                        text.drain(a..b);
                    },
                    5 => if let Some(t) = f.due(now) {
                        let mut found = Vec::new();
                        for w in ["depend of", "I'm agree", "tomorow", "teh"] {
                            if t.contains(w) { found.push(issue(&t, w, "x")); }
                        }
                        // sometimes the answer comes back after more typing
                        if rnd(2) == 0 { let s = String::from_utf16_lossy(&text); f.update(&s, now); }
                        f.checked(&t, found, if rnd(2) == 0 { Some("rewrite".into()) } else { None });
                    },
                    6 => { let n = rnd(f.issues().len() + 1); match rnd(3) { 0 => f.reveal(n), 1 => f.dismiss(n), _ => {
                        if let Some((a, b, fix)) = f.accept(n) {
                            let mut out: Vec<u16> = text[..a].to_vec(); out.extend(fix.encode_utf16()); out.extend(&text[b..]); text = out;
                        }
                    } } },
                    7 => { text.clear(); }
                    _ => {}
                }
                let s = String::from_utf16_lossy(&text);
                if let Some(sent) = f.update(&s, now) {
                    let _ = sent.only_mistakes();
                }
                for (_, i) in f.open_issues() {
                    assert_eq!(slice16(f.text(), i.start, i.end).as_deref(), Some(i.original.as_str()), "round {round}: {:?}", f.text());
                }
            }
        }
    }

}
