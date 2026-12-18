//! Fork: the date the agent is told, without breaking the prompt cache.
//!
//! The system prompt opens the cached prompt prefix. A date written there
//! that follows the clock changes it at every UTC midnight, and a local
//! model then reads the whole conversation again (minutes for a long chat).
//! So the system prompt carries the day the conversation started, which
//! never changes, and a hidden `<date>` note at the end of the conversation
//! says so when a turn starts on a later day.

use appv3_db::{self as db, DbPool, NewMessage};
use serde_json::{json, Map};

/// `extra` key of a date note; its value is the date the note gave.
pub const DATE_NOTE_KEY: &str = "date_note";

fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// `YYYY-MM-DD` at the start of a stored timestamp.
fn day_of(stamp: &str) -> Option<String> {
    let d = stamp.get(..10)?;
    chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok().map(|_| d.to_string())
}

/// The day the conversation started: the first session of the chain `sid`
/// was delegated from, so a member shares its sender's prompt prefix.
pub async fn start_date(pool: &DbPool, sid: &str) -> String {
    let mut id = sid.to_string();
    let mut found = None;
    for _ in 0..8 {
        let Ok(Some(row)) = db::get_session(pool, &id).await else { break };
        found = day_of(&row.created_at).or(found);
        match row.parent_session_id.filter(|p| !p.is_empty()) {
            Some(parent) => id = parent,
            None => break,
        }
    }
    found.unwrap_or_else(today)
}

pub fn note_text(date: &str) -> String {
    format!("<date>\nThe current date (UTC) is now {date}. The date in the system prompt is the day this conversation started.\n</date>")
}

/// The date for the system prompt of `sid`. Saves a `<date>` note first
/// when today is not the last date the session was told.
pub async fn sync(pool: &DbPool, sid: &str) -> String {
    let start = start_date(pool, sid).await;
    sync_at(pool, sid, &start, &today()).await;
    start
}

async fn sync_at(pool: &DbPool, sid: &str, start: &str, today: &str) -> bool {
    if today <= start {
        return false;
    }
    let rows = match db::llm_window_rows(pool, sid, false).await {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("date_note_window_failed session_id={} error={}", sid, e);
            return false;
        }
    };
    let told = rows.iter().rev().find_map(|r| r.extra_json().and_then(|e| e.get(DATE_NOTE_KEY).and_then(|v| v.as_str()).map(String::from)));
    if told.as_deref().unwrap_or(start) >= today {
        return false;
    }
    let mut extra = Map::new();
    extra.insert("hidden_from_user".into(), json!(true));
    extra.insert("hidden_from_summary".into(), json!(true));
    extra.insert(DATE_NOTE_KEY.into(), json!(today));
    let note = NewMessage { kind: Some(db::kind::NOTE.into()), extra: Some(extra), ..NewMessage::user(note_text(today)) };
    match db::save_message(pool, sid, note).await {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("date_note_save_failed session_id={} error={}", sid, e);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool() -> (tempfile::TempDir, DbPool) {
        let dir = tempfile::tempdir().unwrap();
        let pool = db::create_pool(dir.path().join("t.db")).await.unwrap();
        (dir, pool)
    }

    async fn session(pool: &DbPool) -> String {
        let id = uuid::Uuid::now_v7();
        db::create_session(pool, db::NewSession { id: Some(id), ..Default::default() }).await.unwrap();
        id.to_string()
    }

    async fn notes(pool: &DbPool, sid: &str) -> Vec<String> {
        let rows = db::llm_window_rows(pool, sid, true).await.unwrap();
        rows.into_iter().filter(|r| r.extra_json().is_some_and(|e| e.get(DATE_NOTE_KEY).is_some())).map(|r| r.content.unwrap_or_default()).collect()
    }

    #[tokio::test]
    async fn the_prompt_date_is_the_day_the_session_started() {
        let (_dir, pool) = pool().await;
        let sid = session(&pool).await;
        assert_eq!(start_date(&pool, &sid).await, today());
        assert_eq!(sync(&pool, &sid).await, today());
        assert!(notes(&pool, &sid).await.is_empty(), "the same day says nothing");
    }

    #[tokio::test]
    async fn a_later_day_is_told_once_at_the_end_of_the_conversation() {
        let (_dir, pool) = pool().await;
        let sid = session(&pool).await;
        db::save_message(&pool, &sid, NewMessage::user("hello".to_string())).await.unwrap();
        assert!(sync_at(&pool, &sid, "2026-12-17", "2026-12-18").await);
        assert!(!sync_at(&pool, &sid, "2026-12-17", "2026-12-18").await, "the same day again says nothing");
        assert!(sync_at(&pool, &sid, "2026-12-17", "2026-12-19").await);
        assert!(!sync_at(&pool, &sid, "2026-12-17", "2026-12-17").await);
        assert_eq!(notes(&pool, &sid).await, [note_text("2026-12-18"), note_text("2026-12-19")]);
        let rows = db::llm_window_rows(&pool, &sid, true).await.unwrap();
        assert_eq!(rows[0].content.as_deref(), Some("hello"), "earlier messages keep their place");
    }

    #[test]
    fn a_stored_stamp_gives_its_day() {
        assert_eq!(day_of("2026-12-17 05:32:07.196632").as_deref(), Some("2026-12-17"));
        assert_eq!(day_of("2026-12-17T05:32:07Z").as_deref(), Some("2026-12-17"));
        assert_eq!(day_of("nonsense"), None);
    }
}
