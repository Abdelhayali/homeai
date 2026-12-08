//! Fork: `past_chats` â€” the lead agent can list, search and read the user's
//! earlier chats (titles, dates and the user / assistant text), so "what did
//! I ask you last time" has an answer. Sub-agent sessions are left out.

use appv3_tools::{Tool, ToolContext, ToolError, ToolOutput, ToolResult};
use async_trait::async_trait;
use serde_json::{json, Value};
use sqlx::Row;

pub struct PastChatsTool;

fn flat(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(s: &str, n: usize) -> String {
    let t = flat(s);
    if t.chars().count() <= n {
        t
    } else {
        format!("{}â€¦", t.chars().take(n).collect::<String>())
    }
}

fn snippet(text: &str, q: &str, n: usize) -> String {
    let f = flat(text);
    let chars: Vec<char> = f.chars().collect();
    let lower: Vec<char> = f.to_lowercase().chars().collect();
    let ql: Vec<char> = q.to_lowercase().chars().collect();
    if ql.is_empty() || lower.len() != chars.len() {
        return clip(&f, n);
    }
    let pos = (0..lower.len().saturating_sub(ql.len() - 1)).find(|&i| lower[i..i + ql.len()] == ql[..]);
    match pos {
        Some(i) => {
            let start = i.saturating_sub(n / 3);
            let s: String = chars[start..].iter().take(n).collect();
            format!("{}{s}â€¦", if start > 0 { "â€¦" } else { "" })
        }
        None => clip(&f, n),
    }
}

fn s(r: &sqlx::sqlite::SqliteRow, k: &str) -> String {
    r.try_get::<Option<String>, _>(k).ok().flatten().unwrap_or_default()
}

fn day(t: &str) -> String {
    t.chars().take(16).collect()
}

fn title(t: String) -> String {
    if t.trim().is_empty() {
        "(untitled)".into()
    } else {
        t
    }
}

#[async_trait]
impl Tool for PastChatsTool {
    fn name(&self) -> &str {
        "past_chats"
    }

    fn definition(&self) -> Value {
        json!({"type": "function", "function": {
            "name": "past_chats",
            "description": "Look into the user's earlier chats with you (not this one). action 'recent' lists the latest chats (id, date, title, first question); 'search' finds chats whose messages or titles contain all the words; 'read' returns one chat's conversation. Use it whenever the user mentions a previous or last chat, something they asked or told you before, or earlier work.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["recent", "search", "read"]},
                "query": {"type": "string", "description": "Words to search for (search)."},
                "session_id": {"type": "string", "description": "Chat id from recent/search (read)."},
                "limit": {"type": "integer", "description": "How many chats (default 10, max 40)."}
            }, "required": ["action"]}
        }})
    }

    async fn run(&self, ctx: &ToolContext, args: Value) -> ToolResult {
        let action = args.get("action").and_then(Value::as_str).unwrap_or("recent").to_string();
        let limit = args.get("limit").and_then(Value::as_i64).unwrap_or(10).clamp(1, 40);
        let current = ctx.session_id.clone().unwrap_or_default();
        let pool = crate::manager::try_pool().ok_or_else(|| ToolError::Execution("chat history is not available".into()))?;
        let err = |e: sqlx::Error| ToolError::Execution(format!("chat history: {e}"));
        match action.as_str() {
            "recent" => {
                let rows = sqlx::query(
                    "SELECT s.id, s.title, CAST(COALESCE(s.last_message_at, s.updated_at) AS TEXT) AS t, \
                     (SELECT m.content FROM session_messages m WHERE m.session_id = s.id AND m.role = 'user' ORDER BY m.seq, m.created_at LIMIT 1) AS q \
                     FROM chat_sessions s WHERE s.parent_session_id IS NULL AND s.id != ? \
                     AND EXISTS (SELECT 1 FROM session_messages m WHERE m.session_id = s.id AND m.role = 'user') \
                     ORDER BY t DESC LIMIT ?",
                )
                .bind(&current)
                .bind(limit)
                .fetch_all(&pool)
                .await
                .map_err(err)?;
                if rows.is_empty() {
                    return Ok(ToolOutput::text("No earlier chats."));
                }
                let mut out = String::from("Earlier chats, newest first (read one with action read):\n");
                for r in &rows {
                    out.push_str(&format!("- {} Â· {} Â· {} â€” first message: {}\n", s(r, "id"), day(&s(r, "t")), title(s(r, "title")), clip(&s(r, "q"), 160)));
                }
                Ok(ToolOutput::text(out))
            }
            "search" => {
                let q = args.get("query").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if q.is_empty() {
                    return Err(ToolError::Argument("past_chats search: query is required".into()));
                }
                let words: Vec<String> = q.split_whitespace().take(6).map(|w| format!("%{}%", w.replace(['%', '_'], ""))).collect();
                let cond = words.iter().map(|_| "(m.content LIKE ? OR s.title LIKE ?)").collect::<Vec<_>>().join(" AND ");
                let sql = format!(
                    "SELECT s.id, s.title, CAST(COALESCE(s.last_message_at, s.updated_at) AS TEXT) AS t, m.role, m.content \
                     FROM session_messages m JOIN chat_sessions s ON s.id = m.session_id \
                     WHERE s.parent_session_id IS NULL AND s.id != ? AND m.role IN ('user','assistant') AND m.content IS NOT NULL AND {cond} \
                     ORDER BY t DESC, m.seq LIMIT 400"
                );
                // Only "?" placeholders are joined in; the words are bound.
                let mut qq = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&current);
                for w in &words {
                    qq = qq.bind(w.clone()).bind(w.clone());
                }
                let rows = qq.fetch_all(&pool).await.map_err(err)?;
                let first = q.split_whitespace().next().unwrap_or("").to_string();
                let mut seen: Vec<String> = vec![];
                let mut out = String::new();
                for r in &rows {
                    let id = s(r, "id");
                    if seen.contains(&id) {
                        continue;
                    }
                    if seen.len() as i64 >= limit {
                        break;
                    }
                    seen.push(id.clone());
                    out.push_str(&format!("- {id} Â· {} Â· {}\n  {}: {}\n", day(&s(r, "t")), title(s(r, "title")), s(r, "role"), snippet(&s(r, "content"), &first, 220)));
                }
                if out.is_empty() {
                    return Ok(ToolOutput::text(format!("No earlier chat mentions \"{q}\".")));
                }
                Ok(ToolOutput::text(format!("Chats mentioning \"{q}\" (read one with action read and its id):\n{out}")))
            }
            "read" => {
                let sid = args.get("session_id").and_then(Value::as_str).unwrap_or("").trim().to_string();
                if sid.is_empty() {
                    return Err(ToolError::Argument("past_chats read: session_id is required".into()));
                }
                let head = sqlx::query("SELECT title FROM chat_sessions WHERE id = ?")
                    .bind(&sid)
                    .fetch_optional(&pool)
                    .await
                    .map_err(err)?
                    .ok_or_else(|| ToolError::Execution(format!("No chat with id {sid}")))?;
                let rows = sqlx::query(
                    "SELECT role, content FROM session_messages WHERE session_id = ? AND role IN ('user','assistant') \
                     AND content IS NOT NULL AND content != '' ORDER BY seq, created_at",
                )
                .bind(&sid)
                .fetch_all(&pool)
                .await
                .map_err(err)?;
                let mut out = format!("Chat {sid} â€” {}\n\n", title(s(&head, "title")));
                for r in &rows {
                    let c = s(r, "content");
                    let piece = if c.chars().count() > 2500 { format!("{}â€¦", c.chars().take(2500).collect::<String>()) } else { c };
                    out.push_str(&format!("[{}] {piece}\n\n", s(r, "role")));
                    if out.len() > 24_000 {
                        out.push_str("â€¦(rest of the chat cut)");
                        break;
                    }
                }
                Ok(ToolOutput::text(out))
            }
            other => Err(ToolError::Argument(format!("past_chats: unknown action '{other}' (recent, search, read)"))),
        }
    }
}
