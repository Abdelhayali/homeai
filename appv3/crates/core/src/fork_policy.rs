//! Fork policy: whether the user approves file edits and shell commands
//! before they run, and whether the agent is locked inside the project
//! folder. Read from `{config_dir}/fork.yaml`; re-read when the file changes.
//!
//! ```yaml
//! approvals: ask        # ask | partial | auto
//! folder_lock: true     # file tools and shell paths stay inside the project folder
//! ```
//!
//! - `ask`: every `patch` (file edit) and every `shell` command waits for
//!   Apply / Cancel.
//! - `partial`: file edits inside the project run at once (Undo still works);
//!   shell commands that are not read-only wait for Apply / Cancel.
//! - `auto`: nothing asks (upstream behavior).
//!
//! A missing or unreadable file means the safe defaults: `ask` and the lock on.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalMode {
    Ask,
    Partial,
    Auto,
}

impl ApprovalMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ask" => Some(Self::Ask),
            "partial" => Some(Self::Partial),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Partial => "partial",
            Self::Auto => "auto",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForkPolicy {
    pub approvals: ApprovalMode,
    pub folder_lock: bool,
    /// Devices that signed in through the relay (admin password) join
    /// without comparing a code.
    pub auto_approve: bool,
    /// Every agent gets `web_search` / `web_fetch` (off: none does).
    pub web_access: bool,
    /// After every reply, update the memory pages about the user and the
    /// project (`agent/src/hooks/fork_memory.rs`).
    pub memory_update: bool,
    /// Computer role. `false` (Main): this PC runs the model. `true` (Online access): this computer runs
    /// HomeAI itself (agents, terminal, files here) but uses the main PC's model and launcher, through
    /// `main_url` (the main PC's relay address) with `main_key`.
    pub online: bool,
    pub main_url: String,
    pub main_key: String,
    /// Helper agents (the `team` tool's delegated sessions) run on this model, e.g. a second local model, so the
    /// lead and its helpers work at the same time on two models. Empty: the helpers use the lead's model.
    pub helper_model: String,
}

impl Default for ForkPolicy {
    fn default() -> Self {
        Self { approvals: ApprovalMode::Ask, folder_lock: true, auto_approve: true, web_access: true, memory_update: true, online: false, main_url: String::new(), main_key: String::new(), helper_model: String::new() }
    }
}

pub fn path() -> PathBuf {
    crate::settings().config_dir.join("fork.yaml")
}

type Stamp = Option<(SystemTime, u64)>;

static CACHE: Mutex<Option<(Stamp, ForkPolicy)>> = Mutex::new(None);

fn stamp() -> Stamp {
    let m = std::fs::metadata(path()).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Parse `fork.yaml` text; unknown or bad values keep their defaults.
pub fn parse(text: &str) -> ForkPolicy {
    let mut p = ForkPolicy::default();
    let Ok(v) = crate::pyyaml::safe_load_py(text) else { return p };
    let v = v.to_json();
    if let Some(m) = v.get("approvals").and_then(|x| x.as_str()).and_then(ApprovalMode::parse) {
        p.approvals = m;
    }
    if let Some(b) = v.get("folder_lock").and_then(|x| x.as_bool()) {
        p.folder_lock = b;
    }
    if let Some(b) = v.get("auto_approve").and_then(|x| x.as_bool()) {
        p.auto_approve = b;
    }
    if let Some(b) = v.get("web_access").and_then(|x| x.as_bool()) {
        p.web_access = b;
    }
    if let Some(b) = v.get("memory_update").and_then(|x| x.as_bool()) {
        p.memory_update = b;
    }
    if let Some(r) = v.get("role").and_then(|x| x.as_str()) {
        p.online = r.trim().eq_ignore_ascii_case("online");
    }
    if let Some(u) = v.get("main_url").and_then(|x| x.as_str()) {
        p.main_url = u.trim().trim_end_matches('/').to_string();
    }
    if let Some(k) = v.get("main_key").and_then(|x| x.as_str()) {
        p.main_key = k.trim().to_string();
    }
    if let Some(m) = v.get("helper_model").and_then(|x| x.as_str()) {
        p.helper_model = m.trim().to_string();
    }
    p
}

/// Online access: the main PC's address when this computer uses its model (`None` on a Main computer).
pub fn online_main() -> Option<(String, String)> {
    let p = policy();
    (p.online && !p.main_url.is_empty()).then(|| (p.main_url, p.main_key))
}

/// Online access: the local model provider is the main PC's model server behind its relay.
pub fn online_value(name: &str) -> Option<String> {
    let (url, key) = online_main()?;
    match name {
        "LOCALAI_BASE_URL" => Some(format!("{url}/llm/v1")),
        "LOCALAI_API_KEY" => Some(key).filter(|k| !k.is_empty()),
        _ => None,
    }
}

/// Main computer: the key a laptop needs for Online access (`{config_dir}/online-key.txt`, which the relay
/// reads as `RELAY_ONLINE_KEY_FILE`). Made on first use; `renew` makes a new one (old laptops stop working).
pub fn online_key(renew: bool) -> std::io::Result<String> {
    let path = crate::settings().config_dir.join("online-key.txt");
    if !renew {
        if let Ok(k) = std::fs::read_to_string(&path) {
            let k = k.trim().to_string();
            if k.len() >= 16 {
                return Ok(k);
            }
        }
    }
    let k = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, &k)?;
    Ok(k)
}

/// The current policy (cached until `fork.yaml` changes).
pub fn policy() -> ForkPolicy {
    let st = stamp();
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, p)) = cache.as_ref() {
        if *s == st {
            return p.clone();
        }
    }
    let p = std::fs::read_to_string(path()).map(|t| parse(&t)).unwrap_or_default();
    *cache = Some((st, p.clone()));
    p
}

/// Write `fork.yaml` (used by the settings route).
pub fn save(p: &ForkPolicy) -> std::io::Result<()> {
    let text = format!(
        "# Fork policy (see appv3/crates/core/src/fork_policy.rs)\n# approvals: ask | partial | auto\napprovals: {}\nfolder_lock: {}\nauto_approve: {}\nweb_access: {}\nmemory_update: {}\nrole: {}\nmain_url: {}\nmain_key: {}\nhelper_model: {}\n",
        p.approvals.as_str(),
        p.folder_lock,
        p.auto_approve,
        p.web_access,
        p.memory_update,
        if p.online { "online" } else { "main" },
        serde_json::to_string(&p.main_url).unwrap_or_default(),
        serde_json::to_string(&p.main_key).unwrap_or_default(),
        serde_json::to_string(&p.helper_model).unwrap_or_default()
    );
    if let Some(dir) = path().parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path(), text)?;
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modes_and_lock() {
        assert_eq!(parse("approvals: partial\nfolder_lock: false\n"), ForkPolicy { approvals: ApprovalMode::Partial, folder_lock: false, auto_approve: true, web_access: true, memory_update: true, ..Default::default() });
        assert_eq!(parse("approvals: AUTO"), ForkPolicy { approvals: ApprovalMode::Auto, folder_lock: true, auto_approve: true, web_access: true, memory_update: true, ..Default::default() });
        assert_eq!(parse("approvals: nonsense"), ForkPolicy::default());
        assert_eq!(parse(""), ForkPolicy::default());
        assert_eq!(parse(": : :"), ForkPolicy::default());
    }

    #[test]
    fn saved_fields_read_back() {
        let p = ForkPolicy { online: true, main_url: "https://a.b".into(), main_key: "k\"1".into(), helper_model: "local:qwen4:a4500".into(), ..Default::default() };
        let q = |v: &str| serde_json::to_string(v).unwrap();
        let text = format!("role: online\nmain_url: {}\nmain_key: {}\nhelper_model: {}\n", q(&p.main_url), q(&p.main_key), q(&p.helper_model));
        assert_eq!(parse(&text), p);
    }
}
