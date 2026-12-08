//! Fork: the proactive assistant's settings, `{config_dir}/assistant.json`.
//! Email over IMAP (an app password: Gmail, Outlook and most providers allow
//! it), the calendar's private iCal address, and when to brief the user.
//! The password and the iCal address are secrets: never sent back to the UI.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AssistantConfig {
    pub enabled: bool,
    pub imap_host: String,
    pub imap_port: u16,
    pub imap_user: String,
    pub imap_password: String,
    /// Private iCal address (Google: Settings → calendar → "Secret address in
    /// iCal format"; Outlook: Calendar → Shared calendars → Publish → ICS).
    pub ics_url: String,
    /// Local times ("HH:MM") for a briefing: meetings, mail that matters,
    /// draft replies, suggestions.
    pub briefing_times: Vec<String>,
    /// Minutes before a meeting to remind (0 = no reminders).
    pub reminder_minutes: i64,
    /// Extra instructions for every briefing, in the user's words.
    pub notes: String,
}

impl Default for AssistantConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            imap_host: String::new(),
            imap_port: 993,
            imap_user: String::new(),
            imap_password: String::new(),
            ics_url: String::new(),
            briefing_times: vec!["07:30".into(), "13:00".into(), "18:30".into()],
            reminder_minutes: 15,
            notes: String::new(),
        }
    }
}

impl AssistantConfig {
    pub fn has_email(&self) -> bool {
        !self.imap_host.trim().is_empty() && !self.imap_user.trim().is_empty() && !self.imap_password.is_empty()
    }
    pub fn has_calendar(&self) -> bool {
        self.ics_url.trim().starts_with("http")
    }
    /// The IMAP server for well-known addresses when none was typed.
    pub fn guess_host(user: &str) -> Option<&'static str> {
        let d = user.rsplit_once('@')?.1.to_ascii_lowercase();
        Some(match d.as_str() {
            "gmail.com" | "googlemail.com" => "imap.gmail.com",
            "outlook.com" | "hotmail.com" | "live.com" | "msn.com" => "outlook.office365.com",
            "yahoo.com" => "imap.mail.yahoo.com",
            "icloud.com" | "me.com" => "imap.mail.me.com",
            _ => return None,
        })
    }
}

pub fn path() -> PathBuf {
    crate::settings().config_dir.join("assistant.json")
}

pub fn load() -> AssistantConfig {
    std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save(c: &AssistantConfig) -> std::io::Result<()> {
    if let Some(d) = path().parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(path(), serde_json::to_string_pretty(c).unwrap_or_default())
}

/// The folder the assistant's chats work in (files it sends land here).
pub fn workspace() -> PathBuf {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| crate::settings().config_dir.clone());
    home.join("Documents").join("OpenAgentd Assistant")
}
