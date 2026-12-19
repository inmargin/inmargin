//! The writer's dictionary on the device: the server holds the model to it (packages/checker/src/dictionary.ts, the same
//! rules: change both); here it holds the system's spell checker, and what is already marked when a term is added.
use crate::text::slice16;
use crate::Issue;

/// Typographic quotes, dashes and spaces as plain ones, without capitals: one char for one.
fn fold(c: char) -> char {
    match c {
        '‘' | '’' | 'ʼ' | '′' => '\'',
        '“' | '”' | '″' => '"',
        '‐' | '‑' | '–' | '—' => '-',
        '\u{a0}' => ' ',
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Each time `term` stands in the text as words of its own, whatever its capitals: as it is written there.
fn forms(text: &str, term: &str) -> Vec<String> {
    let (chars, term): (Vec<char>, Vec<char>) = (text.chars().collect(), term.chars().map(fold).collect());
    let mut out = Vec::new();
    let mut at = 0;
    while !term.is_empty() && at + term.len() <= chars.len() {
        let end = at + term.len();
        let alone = (at == 0 || !chars[at - 1].is_alphanumeric()) && !chars.get(end).is_some_and(|c| c.is_alphanumeric());
        if alone && chars[at..end].iter().map(|c| fold(*c)).eq(term.iter().copied()) {
            out.push(chars[at..end].iter().collect());
            at = end;
        } else {
            at += 1;
        }
    }
    out
}

/// Whether applying the issue's fix would change one of the terms, its capitals included. A fix that only changes the
/// words around a term doesn't.
pub fn alters(text: &str, i: &Issue, terms: &[String]) -> bool {
    let units = text.encode_utf16().count();
    let (Some(before), Some(after)) = (slice16(text, 0, i.start), slice16(text, i.end, units)) else { return false };
    let fixed = format!("{before}{}{after}", i.fix);
    let count = |all: &[String], f: &String| all.iter().filter(|x| *x == f).count();
    terms.iter().any(|t| {
        let was = forms(text, t);
        if was.is_empty() {
            return false;
        }
        let is = forms(&fixed, t);
        was.iter().any(|f| count(&is, f) < count(&was, f))
    })
}

/// The kinds a name or a term gets marked as: "depend of" isn't one, and must not end up in the dictionary.
const KINDS: [&str; 5] = ["spelling", "word_choice", "false_friend", "punctuation", "other"];
const MAX_WORDS: usize = 3;

/// What "Add to dictionary" adds for an issue: the words its fix changes, without the ones both sides share. None when
/// they can't be a name or a term.
pub fn term_of(i: &Issue) -> Option<String> {
    if !KINDS.contains(&i.category.as_str()) {
        return None;
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (i.original.split_whitespace().collect(), i.fix.split_whitespace().collect());
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let end = a[start..].iter().rev().zip(b[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let bare = |w: &[&str]| w.join(" ").trim_matches(|c: char| c.is_whitespace() || ".,;:!?…\"'“”‘’()[]".contains(c)).to_string();
    let (was, is) = (bare(&a[start..a.len() - end]), bare(&b[start..b.len() - end]));
    let words = was.split_whitespace().count();
    (was != is && (1..=MAX_WORDS).contains(&words) && was.chars().count() <= 100 && was.chars().any(char::is_alphanumeric)).then_some(was)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{text::len16, Action};

    fn issue(text: &str, original: &str, fix: &str, category: &str) -> Issue {
        let start = len16(&text[..text.find(original).unwrap()]);
        Issue {
            start, end: start + len16(original), original: original.into(), fix: fix.into(), category: category.into(),
            severity: "error".into(), hint: "h".into(), explanation: "e".into(), action: Action::None, auto: false, guess: false,
        }
    }

    fn altered(text: &str, original: &str, fix: &str, term: &str) -> bool {
        alters(text, &issue(text, original, fix, "spelling"), &[term.into()])
    }

    #[test]
    fn only_what_changes_a_term_is_altered() {
        let t = "😀 The hompp depend of the review";
        assert!(altered(t, "hompp", "homepage", "Hompp"));
        assert!(altered(t, "hompp", "Hompp", "hompp"), "its capitals are the writer's");
        assert!(!altered(t, "hompp depend of", "hompp depend on", "hompp"));
        assert!(!altered(t, "depend of", "depend on", "hompp"));
        assert!(!altered("two homppes here", "homppes", "homes", "hompp"), "another word");
        assert!(altered("ask the credit desk now", "credit", "Credit", "Credit Desk"), "inside a longer term");
        assert!(altered("a loja D’Or abriu", "D’Or", "Dor", "d'or"), "whatever its quotes");
    }

    #[test]
    fn what_is_added_is_the_word_that_changes() {
        let t = |original: &str, fix: &str, category: &str| term_of(&issue(original, original, fix, category));
        assert_eq!(t("hompp", "homepage", "spelling").as_deref(), Some("hompp"));
        assert_eq!(t("the hompp, today", "the homepage, today", "word_choice").as_deref(), Some("hompp"));
        assert_eq!(t("fechô rh", "Fechô RH", "punctuation").as_deref(), Some("fechô rh"));
        assert_eq!(t("depend of", "depend on", "preposition"), None);
        assert_eq!(t("hello", "hello,", "punctuation"), None, "only punctuation changes");
        assert_eq!(t("go home", "go back home", "other"), None, "nothing of it changes");
        assert_eq!(t("one two three four", "five", "other"), None, "too long for a term");
    }
}
