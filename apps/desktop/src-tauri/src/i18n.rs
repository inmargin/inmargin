// The interface's texts, from the same dictionaries the pages use (ui/gen/strings.js, made from packages/i18n by
// scripts/ui.ts): the menu, the tooltip, the windows' titles. The language follows the system's unless Settings says
// otherwise.
use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

type Dictionaries = HashMap<String, HashMap<String, String>>;

static STRINGS: LazyLock<Dictionaries> = LazyLock::new(|| {
    let js = include_str!("../../ui/gen/strings.js");
    let json = &js[js.find('{').expect("strings.js")..=js.rfind('}').expect("strings.js")];
    serde_json::from_str(json).expect("strings.js")
});
static SYSTEM: LazyLock<Vec<String>> = LazyLock::new(inmargin_ax::languages);

/// The setting: empty follows the system.
static PICKED: RwLock<String> = RwLock::new(String::new());

pub fn pick(language: &str) {
    *PICKED.write().unwrap_or_else(std::sync::PoisonError::into_inner) = language.into();
}

/// The first language of the list that the interface has.
fn choose(picked: &str, preferred: &[String]) -> &'static str {
    let have = |l: &str| ["en", "pt", "es"].into_iter().find(|h| l.get(..2).is_some_and(|p| p.eq_ignore_ascii_case(h)));
    have(picked).or_else(|| preferred.iter().find_map(|l| have(l))).unwrap_or("en")
}

pub fn locale() -> &'static str {
    choose(&PICKED.read().unwrap_or_else(std::sync::PoisonError::into_inner), &SYSTEM)
}

pub fn t(key: &str) -> String {
    tf(key, &[])
}

pub fn tf(key: &str, values: &[(&str, &str)]) -> String {
    tf_in(locale(), key, values)
}

/// In a language of the person's own choosing (explanations have one); English when the interface hasn't it.
pub fn tf_in(language: &str, key: &str, values: &[(&str, &str)]) -> String {
    let text = STRINGS[choose(language, &[])].get(key).cloned().unwrap_or_else(|| key.into());
    values.iter().fold(text, |s, (name, value)| s.replace(&format!("{{{name}}}"), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_system_unless_told() {
        let list = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(choose("", &list(&["fr-CA", "pt-BR", "en-US"])), "pt");
        assert_eq!(choose("es", &list(&["pt-BR"])), "es");
        assert_eq!(choose("", &list(&["de-DE"])), "en");
        assert_eq!(choose("", &[]), "en");
    }

    #[test]
    fn every_text_the_app_says_is_in_the_dictionaries() {
        let mut seen = 0;
        for src in [include_str!("lib.rs"), include_str!("engine.rs")] {
            for call in ["t(\"", "tf(\"", "tf_in(&told_in, \""] {
                for at in src.match_indices(call).filter(|(i, _)| src[..*i].ends_with("i18n::")).map(|(i, c)| i + c.len()) {
                    let key = &src[at..at + src[at..].find('"').unwrap()];
                    seen += 1;
                    for l in ["en", "pt", "es"] {
                        assert!(STRINGS[l].contains_key(key), "{l}: {key}");
                    }
                }
            }
        }
        assert!(seen > 12, "{seen}");
    }
}
