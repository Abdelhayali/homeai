//! Fork: the proactive assistant. Without being asked it
//!
//! - briefs the user at the set times (`briefing_times`): today's meetings,
//!   mail that matters, reply drafts saved to Drafts, and suggestions;
//! - reminds of each meeting `reminder_minutes` before it starts, with what
//!   the mail says about it.
//!
//! Both are scheduled tasks (the app's own scheduler) that all share the name
//! "Assistant", so every message lands in one "Assistant" chat, and a finished
//! run notifies like any scheduled task. Settings: `assistant.json`
//! (`appv3_core::fork_assistant`), edited in the + menu → Assistant.

use appv3_agent::scheduler::{self, TaskCreate};
use appv3_core::fork_assistant::{self, AssistantConfig};
use chrono::{Duration, Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TASK_NAME: &str = "Assistant";
const BRIEF_PREFIX: &str = "assistant-brief-";
const REMIND_PREFIX: &str = "assistant-remind-";

#[derive(Default, Serialize, Deserialize)]
struct State {
    /// What the briefing tasks were made from (recreated when it changes).
    signature: String,
    /// Reminders already scheduled: event uid + start → when.
    reminded: BTreeMap<String, String>,
}

fn state_path() -> std::path::PathBuf {
    appv3_core::settings().config_dir.join("assistant-state.json")
}

fn load_state() -> State {
    std::fs::read_to_string(state_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_state(s: &State) {
    let _ = std::fs::write(state_path(), serde_json::to_string_pretty(s).unwrap_or_default());
}

pub fn briefing_prompt(c: &AssistantConfig) -> String {
    let mut p = String::from(
        "You are my proactive personal assistant. I did not ask anything: this is your scheduled briefing. Work on your own, then send me a short briefing.\n\
         1. Calendar: call calendar_events for today and tomorrow. List meetings with times, flag clashes and anything I must prepare.\n\
         2. Email: call email_list (unread). Skip newsletters, ads and notifications. Summarize what needs me, most urgent first. Read (email_read) the important ones.\n\
         3. For each email that needs a reply from me, write a reply with email_draft (it is only saved in Drafts, never sent) and say which drafts you made.\n\
         4. Suggest 1-3 useful things I did not ask for: follow-ups, deadlines, prep for meetings, ideas from what you know about me.\n\
         Keep it short: headings and bullets. Write in the language I use most (Arabic or English). If email or calendar is not set up, say so in one line and do the rest.",
    );
    if !c.notes.trim().is_empty() {
        p.push_str(&format!("\nMy extra instructions: {}", c.notes.trim()));
    }
    p
}

fn reminder_prompt(e: &appv3_tools::fork_calendar::Event, minutes: i64) -> String {
    format!(
        "Meeting reminder (scheduled, I did not ask): \"{}\" starts at {}{} (in about {minutes} minutes).{}\n\
         Remind me in 2-3 lines. If email_list (query: a key word of the title) shows mail about it, add the one thing I should know. Same language as the title.",
        e.summary,
        e.start.format("%H:%M"),
        if e.location.is_empty() { String::new() } else { format!(" at {}", e.location) },
        if e.description.trim().is_empty() { String::new() } else { format!(" Notes: {}", e.description.trim()) }
    )
}

/// `HH:MM` → cron `M H * * *`.
fn cron_of(t: &str) -> Option<String> {
    let (h, m) = t.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| format!("{m} {h} * * *"))
}

fn workspace() -> String {
    let w = fork_assistant::workspace();
    let _ = std::fs::create_dir_all(&w);
    w.display().to_string()
}

async fn sync_briefings(c: &AssistantConfig, st: &mut State) {
    let sig = format!("{}|{:?}|{}", c.enabled, c.briefing_times, c.notes);
    if sig == st.signature {
        return;
    }
    let sched = scheduler::scheduler();
    if let Ok(tasks) = sched.list_tasks().await {
        for t in tasks.iter().filter(|t| t.slug.starts_with(BRIEF_PREFIX)) {
            let _ = sched.remove(&t.slug).await;
        }
    }
    if c.enabled {
        for t in &c.briefing_times {
            let Some(cron) = cron_of(t) else { continue };
            let slug = format!("{BRIEF_PREFIX}{}", t.replace(':', ""));
            let body = TaskCreate {
                name: TASK_NAME.into(),
                slug: Some(slug.clone()),
                workspace: workspace(),
                schedule_type: "cron".into(),
                cron_expression: Some(cron),
                timezone: scheduler::local_timezone(),
                prompt: briefing_prompt(c),
                session_id: Some("auto".into()),
                enabled: true,
                ..Default::default()
            };
            match sched.create(body).await {
                Ok(_) => tracing::info!("fork_assistant_briefing_scheduled at={t}"),
                Err(e) => tracing::warn!("fork_assistant_briefing_failed at={t} error={e}"),
            }
        }
    }
    st.signature = sig;
}

async fn schedule_reminders(c: &AssistantConfig, st: &mut State) {
    if !c.has_calendar() || c.reminder_minutes <= 0 {
        return;
    }
    let ics = match appv3_tools::fork_calendar::fetch(&c.ics_url).await {
        Ok(t) => t,
        Err(e) => {
            tracing::debug!("fork_assistant_calendar_error error={e}");
            return;
        }
    };
    let now = Local::now();
    let lead = Duration::minutes(c.reminder_minutes);
    let events = appv3_tools::fork_calendar::events_between(&ics, now, now + lead + Duration::minutes(10));
    let sched = scheduler::scheduler();
    for e in events.iter().filter(|e| !e.all_day && e.start > now) {
        let key = format!("{}@{}", e.uid, e.start.to_rfc3339());
        if st.reminded.contains_key(&key) {
            continue;
        }
        let at = (e.start - lead).max(now + Duration::seconds(20));
        let minutes = (e.start - at).num_minutes().max(1);
        let slug = format!("{REMIND_PREFIX}{}", uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, key.as_bytes()).simple());
        let body = TaskCreate {
            name: TASK_NAME.into(),
            slug: Some(slug),
            workspace: workspace(),
            schedule_type: "at".into(),
            at_datetime: Some(at.with_timezone(&Utc)),
            timezone: scheduler::local_timezone(),
            prompt: reminder_prompt(e, minutes),
            session_id: Some("auto".into()),
            max_runs: Some(1),
            enabled: true,
            ..Default::default()
        };
        match sched.create(body).await {
            Ok(_) => tracing::info!("fork_assistant_reminder_scheduled at={}", at.format("%H:%M")),
            Err(e) => tracing::warn!("fork_assistant_reminder_failed error={e}"),
        }
        st.reminded.insert(key, now.to_rfc3339());
    }
    // Forget reminders older than two days, and remove finished reminder tasks.
    let cutoff = (now - Duration::days(2)).to_rfc3339();
    st.reminded.retain(|_, v| *v > cutoff);
    if let Ok(tasks) = sched.list_tasks().await {
        for t in tasks.iter().filter(|t| t.slug.starts_with(REMIND_PREFIX) && t.status == "completed") {
            let _ = sched.remove(&t.slug).await;
        }
    }
}

/// Runs for the server's life: briefings follow the settings, reminders are
/// scheduled from the calendar every 5 minutes.
pub async fn run_loop() {
    tokio::time::sleep(std::time::Duration::from_secs(20)).await;
    let mut tick: u64 = 0;
    loop {
        let c = fork_assistant::load();
        let mut st = load_state();
        sync_briefings(&c, &mut st).await;
        if c.enabled && tick % 5 == 0 {
            schedule_reminders(&c, &mut st).await;
        }
        if tick % 30 == 0 {
            let sched = scheduler::scheduler();
            if let Ok(tasks) = sched.list_tasks().await {
                for t in tasks.iter().filter(|t| t.slug.starts_with(&format!("{BRIEF_PREFIX}now-")) && t.status == "completed") {
                    let _ = sched.remove(&t.slug).await;
                }
            }
        }
        save_state(&st);
        tick += 1;
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}

/// A briefing now (the Assistant screen's "Brief me now").
pub async fn brief_now() -> Result<(), String> {
    let c = fork_assistant::load();
    let slug = format!("{BRIEF_PREFIX}now-{}", Utc::now().timestamp());
    let body = TaskCreate {
        name: TASK_NAME.into(),
        slug: Some(slug),
        workspace: workspace(),
        schedule_type: "at".into(),
        at_datetime: Some(Utc::now() + Duration::seconds(3)),
        timezone: scheduler::local_timezone(),
        prompt: briefing_prompt(&c),
        session_id: Some("auto".into()),
        max_runs: Some(1),
        enabled: true,
        ..Default::default()
    };
    scheduler::scheduler().create(body).await.map(|_| ()).map_err(|e| e.to_string())
}

/// The "Assistant" chat's session id (where every briefing lands).
pub fn session_id() -> String {
    uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, format!("scheduler:{TASK_NAME}").as_bytes()).to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn cron_from_time() {
        assert_eq!(super::cron_of("07:30").as_deref(), Some("30 7 * * *"));
        assert_eq!(super::cron_of("25:00"), None);
    }
}
