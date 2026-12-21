//! Offsets are UTF-16 code units everywhere: the Accessibility API and the server both count that way.

pub fn len16(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The part of `s` between two UTF-16 offsets, or None when they don't fall on characters.
pub fn slice16(s: &str, start: usize, end: usize) -> Option<String> {
    let units: Vec<u16> = s.encode_utf16().collect();
    if start > end || end > units.len() {
        return None;
    }
    String::from_utf16(&units[start..end]).ok()
}

/// What changed between two texts: the common prefix and suffix are kept, `[at, at + removed)` of the old text became
/// `inserted` units of the new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit {
    pub at: usize,
    pub removed: usize,
    pub inserted: usize,
}

pub fn diff(old: &str, new: &str) -> Edit {
    let a: Vec<u16> = old.encode_utf16().collect();
    let b: Vec<u16> = new.encode_utf16().collect();
    let prefix = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a.iter().rev().zip(b.iter().rev()).take(max_suffix).take_while(|(x, y)| x == y).count();
    Edit { at: prefix, removed: a.len() - prefix - suffix, inserted: b.len() - prefix - suffix }
}

/// Where a span of the old text is in the new one; None when the edit touched it.
pub fn remap(e: Edit, start: usize, end: usize) -> Option<(usize, usize)> {
    if end <= e.at {
        Some((start, end))
    } else if start >= e.at + e.removed {
        let shift = e.inserted as isize - e.removed as isize;
        Some(((start as isize + shift) as usize, (end as isize + shift) as usize))
    } else {
        None
    }
}

pub fn words(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
}

/** Whether a field's text is worth a check: words, mostly letters (not a number, a date, a code, an address), and in a
 * form's one-line field (a name, an age, a city) a phrase at least. */
pub fn checkable(s: &str, one_line: bool) -> bool {
    let (mut letters, mut shown) = (0usize, 0usize);
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        shown += 1;
        letters += c.is_alphabetic() as usize;
    }
    words(s) >= if one_line { 4 } else { 2 } && letters * 10 >= shown * 7
}

#[cfg(test)]
mod tests {

    #[test]
    fn what_is_worth_a_check() {
        assert!(checkable("I'm agree with you", false));
        assert!(checkable("depend of you", false), "a message box: two words are enough");
        assert!(!checkable("32 anos", true), "an age in a form");
        assert!(!checkable("Rua Augusta 1500", true), "an address");
        assert!(!checkable("12/03/1990 14:00 - 15:30", false), "numbers");
        assert!(!checkable("ABC-1234 ok", false));
        assert!(checkable("can you send it tomorow", true), "a sentence, even in one line");
        assert!(checkable("vc viu o email?", true));
    }
    use super::*;

    #[test]
    fn utf16() {
        let s = "😀 depend of";
        assert_eq!(len16("😀"), 2);
        assert_eq!(slice16(s, 3, 9).as_deref(), Some("depend"));
        assert_eq!(slice16(s, 1, 2), None);
    }

    #[test]
    fn diffs() {
        assert_eq!(diff("abc", "abc"), Edit { at: 3, removed: 0, inserted: 0 });
        assert_eq!(diff("it depend of", "so it depend of"), Edit { at: 0, removed: 0, inserted: 3 });
        assert_eq!(diff("aaa", "aaaa"), Edit { at: 3, removed: 0, inserted: 1 });
        let e = diff("I'm agree, depend of", "I agree, depend of");
        assert_eq!(remap(e, 11, 20), Some((9, 18)));
        assert_eq!(remap(e, 0, 9), None);
    }
}
