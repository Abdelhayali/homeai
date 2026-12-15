//! Fork: temporary chats. A session started with `temporary=true` is listed
//! here (`{config_dir}/temporary-sessions.json`): it never updates the
//! long-term memory, the sidebar hides it, the web deletes it when the user
//! leaves it, and the server deletes what is left at start and once it has
//! been idle for a while.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

static IDS: Mutex<Option<BTreeSet<String>>> = Mutex::new(None);

fn path() -> PathBuf {
    crate::settings().config_dir.join("temporary-sessions.json")
}

/// Session ids come with or without dashes (stored vs API form): compare them bare.
fn norm(id: &str) -> String {
    id.chars().filter(|c| *c != '-').flat_map(char::to_lowercase).collect()
}

fn with<R>(f: impl FnOnce(&mut BTreeSet<String>) -> R) -> R {
    let mut guard = IDS.lock().unwrap_or_else(|e| e.into_inner());
    let set = guard.get_or_insert_with(|| {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
            .map(|v| v.into_iter().collect())
            .unwrap_or_default()
    });
    f(set)
}

fn save(set: &BTreeSet<String>) {
    let list: Vec<&String> = set.iter().collect();
    if let Ok(s) = serde_json::to_string(&list) {
        let _ = std::fs::write(path(), s);
    }
}

/// Mark a session as temporary.
pub fn mark(session_id: &str) {
    with(|set| {
        if !set.iter().any(|x| norm(x) == norm(session_id)) {
            set.insert(session_id.to_string());
            save(set);
        }
    });
}

/// Forget a session (it was deleted).
pub fn unmark(session_id: &str) {
    with(|set| {
        let before = set.len();
        set.retain(|x| norm(x) != norm(session_id));
        if set.len() != before {
            save(set);
        }
    });
}

pub fn is_temporary(session_id: &str) -> bool {
    with(|set| set.iter().any(|x| norm(x) == norm(session_id)))
}

/// Every temporary session id, as it was marked.
pub fn all() -> Vec<String> {
    with(|set| set.iter().cloned().collect())
}

#[cfg(test)]
mod tests {
    use super::norm;

    #[test]
    fn ids_compare_with_or_without_dashes() {
        assert_eq!(norm("AB12-cd34"), norm("ab12cd34"));
    }
}
