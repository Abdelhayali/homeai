//! Fork: the assistant's calendar, read from the private iCal (ICS) address
//! Google Calendar and Outlook both publish. Repeating events are expanded
//! (RRULE / EXDATE). Read-only.

use chrono::{DateTime, Duration, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use std::sync::Mutex;

#[derive(Clone, Debug)]
pub struct Event {
    pub uid: String,
    pub start: DateTime<Local>,
    pub end: Option<DateTime<Local>>,
    pub all_day: bool,
    pub summary: String,
    pub location: String,
    pub description: String,
}

static CACHE: Mutex<Option<(String, std::time::Instant, String)>> = Mutex::new(None);

/// The ICS text, cached for 5 minutes.
pub async fn fetch(url: &str) -> Result<String, String> {
    if let Some((u, t, body)) = CACHE.lock().unwrap().as_ref() {
        if u == url && t.elapsed().as_secs() < 300 {
            return Ok(body.clone());
        }
    }
    let url2 = url.replace("webcal://", "https://");
    let r = appv3_providers::openai::shared_client().get(&url2).timeout(std::time::Duration::from_secs(30)).send().await.map_err(|e| format!("Calendar: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Calendar: HTTP {}", r.status()));
    }
    let body = r.text().await.map_err(|e| e.to_string())?;
    if !body.contains("BEGIN:VCALENDAR") {
        return Err("That address is not an iCal (ICS) calendar".into());
    }
    *CACHE.lock().unwrap() = Some((url.to_string(), std::time::Instant::now(), body.clone()));
    Ok(body)
}

fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in ics.split('\n') {
        let l = raw.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&l[1..]);
        } else {
            out.push(l.to_string());
        }
    }
    out
}

fn unescape(v: &str) -> String {
    v.replace("\\n", "\n").replace("\\N", "\n").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

/// `(name, params, value)` of a content line.
fn split(line: &str) -> Option<(String, String, String)> {
    let colon = line.find(':')?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some((name.to_ascii_uppercase(), params.to_string(), value.to_string()))
}

fn tzid(params: &str) -> Option<String> {
    params.split(';').find_map(|p| p.strip_prefix("TZID=")).map(|t| t.trim_matches('"').to_string())
}

/// A DTSTART-like value as local time; `bool` = date only.
fn parse_dt(params: &str, value: &str) -> Option<(DateTime<Local>, bool)> {
    let v = value.trim();
    if params.contains("VALUE=DATE") && !params.contains("DATE-TIME") || (v.len() == 8 && !v.contains('T')) {
        let d = NaiveDate::parse_from_str(v, "%Y%m%d").ok()?;
        return Some((Local.from_local_datetime(&d.and_hms_opt(0, 0, 0)?).single()?, true));
    }
    if let Some(z) = v.strip_suffix('Z') {
        let n = NaiveDateTime::parse_from_str(z, "%Y%m%dT%H%M%S").ok()?;
        return Some((Utc.from_utc_datetime(&n).with_timezone(&Local), false));
    }
    let n = NaiveDateTime::parse_from_str(v, "%Y%m%dT%H%M%S").ok()?;
    if let Some(tz) = tzid(params).and_then(|t| t.parse::<chrono_tz::Tz>().ok()) {
        return Some((tz.from_local_datetime(&n).earliest()?.with_timezone(&Local), false));
    }
    Some((Local.from_local_datetime(&n).earliest()?, false))
}

struct Raw {
    uid: String,
    start: Option<(DateTime<Local>, bool)>,
    end: Option<DateTime<Local>>,
    summary: String,
    location: String,
    description: String,
    rrule: Option<String>,
    exdates: Vec<DateTime<Local>>,
    recurrence_id: Option<DateTime<Local>>,
    cancelled: bool,
}

/// Events overlapping `[from, to)`, sorted by start.
pub fn events_between(ics: &str, from: DateTime<Local>, to: DateTime<Local>) -> Vec<Event> {
    let mut raws: Vec<Raw> = Vec::new();
    let mut cur: Option<Raw> = None;
    for line in unfold(ics) {
        if line == "BEGIN:VEVENT" {
            cur = Some(Raw { uid: String::new(), start: None, end: None, summary: String::new(), location: String::new(), description: String::new(), rrule: None, exdates: vec![], recurrence_id: None, cancelled: false });
            continue;
        }
        if line == "END:VEVENT" {
            if let Some(r) = cur.take() {
                raws.push(r);
            }
            continue;
        }
        let Some(r) = cur.as_mut() else { continue };
        let Some((name, params, value)) = split(&line) else { continue };
        match name.as_str() {
            "UID" => r.uid = value,
            "DTSTART" => r.start = parse_dt(&params, &value),
            "DTEND" => r.end = parse_dt(&params, &value).map(|x| x.0),
            "SUMMARY" => r.summary = unescape(&value),
            "LOCATION" => r.location = unescape(&value),
            "DESCRIPTION" => r.description = unescape(&value).chars().take(400).collect(),
            "RRULE" => r.rrule = Some(value),
            "EXDATE" => r.exdates.extend(value.split(',').filter_map(|v| parse_dt(&params, v).map(|x| x.0))),
            "RECURRENCE-ID" => r.recurrence_id = parse_dt(&params, &value).map(|x| x.0),
            "STATUS" => r.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    // Moved or changed single occurrences replace the series' one.
    let overrides: Vec<(String, DateTime<Local>)> = raws.iter().filter_map(|r| r.recurrence_id.map(|d| (r.uid.clone(), d))).collect();
    let mut out = Vec::new();
    for r in &raws {
        let Some((start, all_day)) = r.start else { continue };
        if r.cancelled {
            continue;
        }
        let dur = r.end.map(|e| e - start).unwrap_or(if all_day { Duration::days(1) } else { Duration::hours(1) });
        let mut starts: Vec<DateTime<Local>> = Vec::new();
        match (&r.rrule, r.recurrence_id) {
            (Some(rule), None) => {
                for s in expand(start, rule, from - dur, to) {
                    if r.exdates.iter().any(|x| (*x - s).num_minutes().abs() < 1) || overrides.iter().any(|(u, d)| *u == r.uid && (*d - s).num_minutes().abs() < 1) {
                        continue;
                    }
                    starts.push(s);
                }
            }
            _ => starts.push(start),
        }
        for s in starts {
            let e = s + dur;
            if e > from && s < to {
                out.push(Event { uid: r.uid.clone(), start: s, end: Some(e), all_day, summary: r.summary.clone(), location: r.location.clone(), description: r.description.clone() });
            }
        }
    }
    out.sort_by_key(|e| e.start);
    out
}

/// Occurrences of `rule` starting at `start`, between `from` and `to`.
fn expand(start: DateTime<Local>, rule: &str, from: DateTime<Local>, to: DateTime<Local>) -> Vec<DateTime<Local>> {
    let text = format!("DTSTART:{}\nRRULE:{}", start.with_timezone(&Utc).format("%Y%m%dT%H%M%SZ"), rule);
    let Ok(set) = text.parse::<rrule::RRuleSet>() else { return vec![start] };
    let a = from.with_timezone(&rrule::Tz::UTC);
    let b = to.with_timezone(&rrule::Tz::UTC);
    set.after(a).before(b).all(500).dates.into_iter().map(|d| d.with_timezone(&Local)).collect()
}

pub fn format(events: &[Event]) -> String {
    if events.is_empty() {
        return "No events.".into();
    }
    events
        .iter()
        .map(|e| {
            let when = if e.all_day {
                format!("{} (all day)", e.start.format("%a %Y-%m-%d"))
            } else {
                format!("{} – {}", e.start.format("%a %Y-%m-%d %H:%M"), e.end.map(|x| x.format("%H:%M").to_string()).unwrap_or_default())
            };
            let mut s = format!("- {when}: {}", if e.summary.is_empty() { "(no title)" } else { &e.summary });
            if !e.location.is_empty() {
                s.push_str(&format!(" @ {}", e.location));
            }
            if !e.description.trim().is_empty() {
                s.push_str(&format!("\n  {}", e.description.trim().replace('\n', " ")));
            }
            s
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekly_event_expands() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261201T090000Z\r\nDTEND:20261201T100000Z\r\nRRULE:FREQ=WEEKLY;COUNT=10\r\nSUMMARY:Stand\r\n up\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let from = Utc.with_ymd_and_hms(2026, 12, 7, 0, 0, 0).unwrap().with_timezone(&Local);
        let to = from + Duration::days(14);
        let ev = events_between(ics, from, to);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].summary, "Standup");
    }
}
