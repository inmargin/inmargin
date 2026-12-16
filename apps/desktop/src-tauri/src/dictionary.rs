// The writer's dictionary, kept on the server by workspace, with a copy here (dictionary.json) for the system's spell
// checker. The copy belongs to the account it was read as, and follows the server's: terms also come and go in the web
// app and on the writer's other computers.
use crate::{api, config, engine::Shared};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// How often the server's is asked for, while a text field is being followed.
pub const SYNC_EVERY: Duration = Duration::from_secs(60);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Term {
    pub id: String,
    pub term: String,
}

#[derive(Serialize, Deserialize)]
struct Copy {
    origin: config::Origin,
    terms: Vec<Term>,
}

fn path() -> std::path::PathBuf {
    config::dir().join("dictionary.json")
}

/// The copy, if it is this account's.
pub fn load(now: &config::Origin) -> Vec<Term> {
    let copy = std::fs::read(path()).ok().and_then(|b| serde_json::from_slice::<Copy>(&b).ok());
    copy.filter(|c| c.origin.delivers_with(now)).map(|c| c.terms).unwrap_or_default()
}

fn save(origin: &config::Origin, terms: &[Term]) {
    let copy = Copy { origin: origin.clone(), terms: terms.to_vec() };
    if let Err(e) = serde_json::to_string(&copy).map_err(Into::into).and_then(|t| api::replace(&path(), &t)) {
        eprintln!("dictionary: {e}");
    }
}

/// Takes the server's dictionary, unless it changed here while asking (the next time, then).
pub async fn sync(state: Shared, origin: config::Origin) {
    let before = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner).dictionary_version();
    match api::dictionary(&origin).await {
        Ok(terms) => {
            let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if s.dictionary_version() == before && s.set_dictionary(&origin, terms) {
                save(&origin, s.dictionary());
            }
        }
        Err(e) => eprintln!("dictionary: {e}"),
    }
}

/// Adds a term on the server, then here. Nothing changes when the server can't be reached.
pub async fn add(state: &Shared, origin: &config::Origin, term: &str) -> anyhow::Result<()> {
    let added = api::add_term(origin, term).await?;
    let mut s = state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut terms: Vec<Term> = s.dictionary().iter().filter(|t| t.id != added.id).cloned().collect();
    terms.push(added);
    if s.set_dictionary(origin, terms) {
        save(origin, s.dictionary());
    }
    Ok(())
}
