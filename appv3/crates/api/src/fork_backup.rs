//! Fork: copies of the chat database.
//!
//! One copy a day is made by itself and the newest seven are kept; "Back up
//! now" in Settings makes one more, which is never removed. A copy is a
//! whole, consistent database file (SQLite `VACUUM INTO`), made while the
//! app runs. To go back to one: quit the app and put the copy in place of
//! `openagentd.db`.
//!
//! Where: `HOMEAI_BACKUP_DIR`, else `D:\HomeAI Backups` on a PC with a D:
//! drive (another disk than the chats), else `backups` beside the database.
//! A server with its own data folder or database (tests, a second
//! instance) always uses the folder beside its database.

use appv3_db::DbPool;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const AUTO_PREFIX: &str = "chats-auto-";
const MANUAL_PREFIX: &str = "chats-";
const KEEP_AUTO: usize = 7;
const DAY: Duration = Duration::from_secs(24 * 3600);

pub fn backup_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("HOMEAI_BACKUP_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let own_data = std::env::var_os("OPENAGENTD_DATA_DIR").is_some() || std::env::var_os("OPENAGENTD_DATABASE_URL").is_some();
    if cfg!(windows) && !own_data && Path::new("D:\\").is_dir() {
        return PathBuf::from("D:\\HomeAI Backups");
    }
    appv3_core::settings().database_path.parent().map(|p| p.join("backups")).unwrap_or_else(|| PathBuf::from("backups"))
}

/// The copies in `dir` whose names start with `prefix`, newest first.
fn copies(dir: &Path, prefix: &str) -> Vec<(PathBuf, SystemTime, u64)> {
    let mut found: Vec<(PathBuf, SystemTime, u64)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(prefix) || !name.ends_with(".db") {
                return None;
            }
            let meta = entry.metadata().ok()?;
            Some((entry.path(), meta.modified().ok()?, meta.len()))
        })
        .collect();
    found.sort_by(|a, b| b.1.cmp(&a.1));
    found
}

/// Write a copy named `<prefix><date-time>.db` into `dir`.
pub async fn write_copy(pool: &DbPool, dir: &Path, prefix: &str) -> anyhow::Result<(PathBuf, u64)> {
    std::fs::create_dir_all(dir)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let path = dir.join(format!("{prefix}{stamp}.db"));
    if path.exists() {
        anyhow::bail!("a copy named {} exists already", path.display());
    }
    sqlx::query("VACUUM INTO ?").bind(path.to_string_lossy().to_string()).execute(pool).await?;
    let size = std::fs::metadata(&path)?.len();
    Ok((path, size))
}

/// Remove the automatic copies beyond the newest `keep`.
fn prune(dir: &Path, keep: usize) -> usize {
    let mut removed = 0;
    for (path, _, _) in copies(dir, AUTO_PREFIX).into_iter().skip(keep) {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Make today's automatic copy when the newest one is a day old or more.
pub async fn auto_copy_if_due(pool: &DbPool, dir: &Path) -> anyhow::Result<Option<PathBuf>> {
    let due = match copies(dir, AUTO_PREFIX).first() {
        Some((_, at, _)) => at.elapsed().map(|age| age >= DAY).unwrap_or(true),
        None => true,
    };
    if !due {
        return Ok(None);
    }
    let (path, size) = write_copy(pool, dir, AUTO_PREFIX).await?;
    let removed = prune(dir, KEEP_AUTO);
    tracing::info!("fork_backup_made path={} bytes={} removed_old={}", path.display(), size, removed);
    Ok(Some(path))
}

/// The daily copy: first five minutes after start, then checked every hour.
/// `HOMEAI_NO_AUTO_BACKUP=1` turns it off.
pub fn start_daily(pool: DbPool) {
    if std::env::var_os("HOMEAI_NO_AUTO_BACKUP").is_some() {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(300)).await;
        loop {
            if let Err(e) = auto_copy_if_due(&pool, &backup_dir()).await {
                tracing::warn!("fork_backup_failed error={}", e);
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

/// What Settings shows: the folder, and the newest copy of either kind.
pub fn status() -> serde_json::Value {
    let dir = backup_dir();
    // The manual prefix is the start of the automatic one, so this lists both.
    let all = copies(&dir, MANUAL_PREFIX);
    let newest = all.first().map(|(path, at, size)| {
        let at: chrono::DateTime<chrono::Local> = (*at).into();
        serde_json::json!({"name": path.file_name().map(|n| n.to_string_lossy().to_string()), "at": at.format("%Y-%m-%d %H:%M").to_string(), "bytes": size})
    });
    serde_json::json!({"folder": dir.display().to_string(), "count": all.len(), "newest": newest, "keeps": KEEP_AUTO})
}

/// "Back up now": a copy that is never removed.
pub async fn backup_now(pool: &DbPool) -> anyhow::Result<serde_json::Value> {
    let (path, size) = write_copy(pool, &backup_dir(), MANUAL_PREFIX).await?;
    tracing::info!("fork_backup_made path={} bytes={} manual=true", path.display(), size);
    Ok(status())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn pool(dir: &Path) -> DbPool {
        appv3_db::create_pool(dir.join("t.db")).await.unwrap()
    }

    #[tokio::test]
    async fn a_copy_is_a_whole_database_that_opens() {
        let dir = tempfile::tempdir().unwrap();
        let pool = pool(dir.path()).await;
        let id = uuid::Uuid::now_v7();
        appv3_db::create_session(&pool, appv3_db::NewSession { id: Some(id), ..Default::default() }).await.unwrap();
        let out = dir.path().join("copies");
        let (path, size) = write_copy(&pool, &out, MANUAL_PREFIX).await.unwrap();
        assert!(size > 0 && path.starts_with(&out));
        let copy = appv3_db::create_pool(&path).await.unwrap();
        assert!(appv3_db::get_session(&copy, &id.to_string()).await.unwrap().is_some(), "the copy holds the chat");
    }

    #[tokio::test]
    async fn the_daily_copy_is_made_once_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let pool = pool(dir.path()).await;
        let out = dir.path().join("copies");
        assert!(auto_copy_if_due(&pool, &out).await.unwrap().is_some());
        assert!(auto_copy_if_due(&pool, &out).await.unwrap().is_none(), "the newest copy is fresh");
        assert_eq!(copies(&out, AUTO_PREFIX).len(), 1);
    }

    #[test]
    fn only_old_automatic_copies_are_removed() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..9 {
            std::fs::write(dir.path().join(format!("{AUTO_PREFIX}2026-12-0{}-000000.db", i + 1)), b"x").unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        std::fs::write(dir.path().join("chats-2026-11-01-000000.db"), b"x").unwrap();
        assert_eq!(prune(dir.path(), 7), 2);
        let left: Vec<String> = copies(dir.path(), AUTO_PREFIX).into_iter().map(|(p, _, _)| p.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(left.len(), 7);
        assert!(left[0].contains("12-09") && !left.iter().any(|n| n.contains("12-01") || n.contains("12-02")), "{left:?}");
        assert!(dir.path().join("chats-2026-11-01-000000.db").exists(), "a copy made by hand stays");
    }
}
