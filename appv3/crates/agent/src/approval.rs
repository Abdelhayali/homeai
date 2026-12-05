//! Fork: the user approves file edits and shell commands before they run.
//!
//! The mode comes from `fork.yaml` (`approvals: ask | partial | auto`, see
//! [`appv3_core::fork_policy`]). A gated call does not run: it opens the
//! ordinary confirmation card ([`crate::confirm`]) showing the exact command
//! or patch. **Apply** records a one-time approval for that exact call and
//! tells the agent to repeat it; the repeated call (same tool, same
//! arguments) then runs without asking. **Cancel** (or a typed reply)
//! leaves everything unchanged and the agent reads why.

use crate::confirm::Proposal;
use appv3_core::fork_policy::{policy, ApprovalMode};
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The `type` of the change an approval card stores.
pub const APPROVAL_CHANGE: &str = "fork_tool_approval";
/// How long an approval waits for the agent to repeat the call.
const APPROVAL_TTL: Duration = Duration::from_secs(30 * 60);
/// Longest command or patch shown on the card.
const SHOW_MAX_CHARS: usize = 6000;

static APPROVED: Mutex<Option<HashMap<u64, Instant>>> = Mutex::new(None);

/// Arguments normalised (parsed and re-serialised), so whitespace in the
/// model's JSON does not make a repeated call look different.
fn key(name: &str, args: &str) -> u64 {
    let norm = serde_json::from_str::<Value>(args).map(|v| v.to_string()).unwrap_or_else(|_| args.trim().to_string());
    let mut h = DefaultHasher::new();
    name.hash(&mut h);
    norm.hash(&mut h);
    h.finish()
}

fn with_approved<R>(f: impl FnOnce(&mut HashMap<u64, Instant>) -> R) -> R {
    let mut g = APPROVED.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    map.retain(|_, t| t.elapsed() < APPROVAL_TTL);
    f(map)
}

fn shell_command(args: &str) -> String {
    serde_json::from_str::<Value>(args)
        .ok()
        .and_then(|v| v.get("command").or_else(|| v.get("cmd")).and_then(Value::as_str).map(String::from))
        .unwrap_or_default()
}

/// First words of commands that only read. Anything else (and any
/// redirection, substitution or unknown program) counts as a change.
const READ_ONLY: &[&str] = &[
    "ls", "dir", "pwd", "cat", "type", "head", "tail", "wc", "grep", "rg", "findstr", "tree", "stat", "file", "du", "df", "which", "where", "echo", "date",
    "whoami", "hostname", "uname", "get-childitem", "gci", "get-content", "gc", "select-string", "sls", "test-path", "get-location", "get-item", "resolve-path",
    "measure-object", "sort", "uniq", "cut", "less", "more", "sha256sum", "md5sum", "nvidia-smi",
];
/// `git` subcommands that only read.
const GIT_READ_ONLY: &[&str] = &["status", "diff", "log", "show", "branch", "rev-parse", "ls-files", "blame", "remote", "describe", "tag", "shortlog", "grep"];

/// Whether `command` only reads (best effort, conservative).
pub fn read_only_shell(command: &str) -> bool {
    let c = command.trim();
    if c.is_empty() || c.contains('>') || c.contains('`') || c.contains("$(") || c.contains("<(") {
        return false;
    }
    let normalised = c.replace("&&", "\n").replace("||", "\n").replace([';', '|'], "\n");
    normalised.lines().map(str::trim).filter(|s| !s.is_empty()).all(|seg| {
        let mut words = seg.split_whitespace();
        let first = words.next().unwrap_or("").trim_matches(|ch| ch == '"' || ch == '\'').to_ascii_lowercase();
        let first = first.rsplit(['/', '\\']).next().unwrap_or("").trim_end_matches(".exe").to_string();
        match first.as_str() {
            "git" => words.next().is_some_and(|sub| GIT_READ_ONLY.contains(&sub.to_ascii_lowercase().as_str())),
            "find" => !seg.contains("-delete") && !seg.contains("-exec") && !seg.contains("-ok"),
            "sort" => !seg.contains("-o"),
            w => READ_ONLY.contains(&w),
        }
    })
}

/// Whether `name(args)` must be approved under the current mode.
pub fn gated(name: &str, args: &str) -> bool {
    match policy().approvals {
        ApprovalMode::Auto => false,
        ApprovalMode::Ask => name == "patch" || name == "shell",
        ApprovalMode::Partial => name == "shell" && !read_only_shell(&shell_command(args)),
    }
}

fn is_approved(name: &str, args: &str) -> bool {
    let k = key(name, args);
    with_approved(|m| m.contains_key(&k))
}

/// Whether the call opens an approval card (gated and not yet approved).
pub fn needs_card(name: &str, args: &str) -> bool {
    gated(name, args) && !is_approved(name, args)
}

/// Use up the approval of exactly this call; `true` when there was one.
pub fn take(name: &str, args: &str) -> bool {
    let k = key(name, args);
    with_approved(|m| m.remove(&k).is_some())
}

fn clip(s: &str) -> String {
    if s.chars().count() <= SHOW_MAX_CHARS {
        return s.to_string();
    }
    let head: String = s.chars().take(SHOW_MAX_CHARS).collect();
    format!("{head}\n… ({} more characters)", s.chars().count() - SHOW_MAX_CHARS)
}

fn fence(s: &str) -> String {
    let ticks = if s.contains("```") { "````" } else { "```" };
    format!("{ticks}\n{s}\n{ticks}")
}

/// The card for a gated call.
pub fn proposal(name: &str, args: &str) -> Proposal {
    let v = serde_json::from_str::<Value>(args).unwrap_or(Value::Null);
    let (question, apply) = match name {
        "shell" => {
            let cmd = shell_command(args);
            let cwd = v.get("cwd").or_else(|| v.get("workdir")).and_then(Value::as_str).map(|d| format!(" in `{d}`")).unwrap_or_default();
            (format!("Run this command{cwd}?\n\n{}", fence(&clip(&cmd))), "Runs the command once, exactly as shown.".to_string())
        }
        "patch" => {
            let text = ["patch_text", "patch", "text", "content", "diff"].iter().find_map(|k| v.get(*k).and_then(Value::as_str)).unwrap_or_default();
            (format!("Apply this edit?\n\n{}", fence(&clip(text))), "Applies the edit once, exactly as shown.".to_string())
        }
        other => (format!("Allow `{other}`?\n\n{}", fence(&clip(args))), "Runs it once.".to_string()),
    };
    Proposal { question, apply, change: json!({"type": APPROVAL_CHANGE, "tool": name, "key": key(name, args).to_string()}) }
}

/// **Apply** on an approval card: remember the approval for the repeat.
pub fn apply(change: &Value) -> Result<String, String> {
    let tool = change["tool"].as_str().unwrap_or("the tool");
    let k: u64 = change["key"].as_str().and_then(|s| s.parse().ok()).ok_or("the card holds no call.")?;
    with_approved(|m| m.insert(k, Instant::now()));
    Ok(format!("Approved: call `{tool}` again now with exactly the same arguments; it will run without asking."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_commands() {
        for c in ["ls -la", "git status", "git diff HEAD~1", "cat a.txt | grep x", "Get-ChildItem src", "rg foo && wc -l x", "find . -name '*.rs'"] {
            assert!(read_only_shell(c), "{c}");
        }
        for c in ["rm -rf x", "echo hi > a.txt", "git commit -m x", "npm install", "cat $(whoami)", "find . -delete", "python x.py", "ls; rm a", ""] {
            assert!(!read_only_shell(c), "{c}");
        }
    }

    #[test]
    fn approval_is_one_time_and_exact() {
        let args = r#"{"command": "touch x"}"#;
        let p = proposal("shell", args);
        assert!(p.question.contains("touch x"));
        assert!(!take("shell", args));
        apply(&p.change).unwrap();
        assert!(is_approved("shell", r#"{ "command":"touch x" }"#), "whitespace does not matter");
        assert!(!is_approved("shell", r#"{"command": "touch y"}"#));
        assert!(take("shell", args));
        assert!(!take("shell", args), "used once");
    }
}
