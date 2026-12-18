//! Fork: `/api/fork`. The phone reaches only this server (through the
//! tunnel), so these routes relay to services on the computer:
//!
//! - the DualGPU model launcher (`FORK_LAUNCHER_URL`, default
//!   `http://127.0.0.1:7860`): list models, load or stop one, and the
//!   computer's GPU / RAM / CPU status;
//! - a speech-to-text server with the OpenAI `audio/transcriptions` API
//!   (`FORK_STT_URL`, default `http://127.0.0.1:8090/v1`, e.g. whisper.cpp's
//!   server) for voice input on the desktop.

use crate::error::{ApiError, ApiResult};
use crate::util::*;
use crate::AppState;
use axum::extract::{FromRequest, Multipart, Request};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use bytes::Bytes;
use serde_json::{json, Value};
use std::time::Duration;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/launcher/status", get(launcher_status))
        .route("/launcher/models", get(launcher_models))
        .route("/launcher/start", post(launcher_start))
        .route("/launcher/stop", post(launcher_stop))
        .route("/transcribe", post(transcribe))
        .route("/memory", get(memory_get).put(memory_put))
        .route("/assistant", get(assistant_get).put(assistant_put))
        .route("/assistant/test", post(assistant_test))
        .route("/assistant/brief", post(assistant_brief))
        .route("/backup", get(backup_get).post(backup_post))
}

fn launcher_url() -> String {
    // Online access: the main PC's launcher behind its relay.
    if let Some((url, _)) = appv3_core::fork_policy::online_main() {
        return format!("{url}/launcher");
    }
    std::env::var("FORK_LAUNCHER_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "http://127.0.0.1:7860".into()).trim_end_matches('/').to_string()
}

fn stt_url() -> String {
    std::env::var("FORK_STT_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "http://127.0.0.1:8090/v1".into()).trim_end_matches('/').to_string()
}

fn unreachable(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(502, format!("The DualGPU launcher is not running on this computer (HomeAI starts it from D:\\DualGPU; or run START-GUI.bat): {e}"))
}

/// The main PC's key on an Online-access computer.
fn launcher_auth(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    match appv3_core::fork_policy::online_main() {
        Some((_, key)) if !key.is_empty() => req.bearer_auth(key),
        _ => req,
    }
}

async fn launcher_get(path: &str) -> ApiResult<Value> {
    let r = launcher_auth(crate::providers::reqwest_client().get(format!("{}{path}", launcher_url()))).timeout(Duration::from_secs(15)).send().await.map_err(unreachable)?;
    r.json::<Value>().await.map_err(unreachable)
}

async fn launcher_post(path: &str, body: Value) -> ApiResult<Value> {
    let r = launcher_auth(crate::providers::reqwest_client().post(format!("{}{path}", launcher_url()))).json(&body).timeout(Duration::from_secs(60)).send().await.map_err(unreachable)?;
    let status = r.status().as_u16();
    let v = r.json::<Value>().await.unwrap_or(Value::Null);
    if status >= 400 || v.get("ok") == Some(&Value::Bool(false)) {
        let msg = v.get("error").and_then(Value::as_str).unwrap_or("the launcher refused").to_string();
        return Err(ApiError::new(422, msg));
    }
    Ok(v)
}

/// The running model, its health, the GPUs, RAM and CPU (the log trimmed).
async fn launcher_status() -> ApiResult<Response> {
    let mut v = launcher_get("/api/status").await?;
    if let Some(log) = v.get_mut("log").and_then(Value::as_array_mut) {
        let keep = log.len().saturating_sub(12);
        log.drain(..keep);
    }
    Ok(json(v))
}

/// Every model with its presets, and which ones are installed.
async fn launcher_models() -> ApiResult<Response> {
    let v = launcher_get("/api/catalog").await?;
    let status = v.get("status").cloned().unwrap_or(Value::Null);
    let models: Vec<Value> = v
        .pointer("/catalog/models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|m| !m.get("hidden").and_then(Value::as_bool).unwrap_or(false))
        .map(|m| {
            let id = m.get("id").cloned().unwrap_or(Value::Null);
            let st = id.as_str().and_then(|i| status.get(i));
            // The launcher says which presets can start now (a Strata setup runs from its own files); an older
            // launcher only lists the model's files.
            let ready: Option<Vec<&str>> = st.and_then(|s| s.get("ready_presets")).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect());
            let all_files = id.as_str().and_then(|i| status.get(i)).and_then(|s| s.get("files")).and_then(Value::as_array).map(|f| f.iter().all(|x| x.get("have").and_then(Value::as_bool).unwrap_or(false))).unwrap_or(true);
            let installed = ready.as_ref().map_or(all_files, |r| !r.is_empty());
            let presets: Vec<Value> = m
                .get("presets")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter(|p| ready.as_ref().is_none_or(|r| p.get("id").and_then(Value::as_str).is_some_and(|i| r.contains(&i))))
                .map(|p| json!({"id": p.get("id"), "name": p.get("name"), "kernel": p.get("kernel"), "bench": p.get("bench")}))
                .collect();
            json!({"id": id, "name": m.get("name"), "desc": m.get("desc"), "installed": installed, "presets": presets})
        })
        // Fork: only models that can start are listed (downloading stays in the launcher).
        .filter(|m| m.get("installed").and_then(Value::as_bool).unwrap_or(false))
        .collect();
    Ok(json(json!({"models": models, "default_model": v.pointer("/catalog/default_model")})))
}

async fn launcher_start(raw: Bytes) -> ApiResult<Response> {
    let b: Value = serde_json::from_slice(&raw).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let field = |k: &str| b.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).ok_or_else(|| ApiError::unprocessable(format!("{k} is required")));
    let (id, preset, kernel) = (field("id")?, field("preset")?, field("kernel")?);
    // Model 1 (slot 0) or Model 2 (slot 1): the launcher runs two models at once.
    let slot = b.get("slot").and_then(Value::as_u64).unwrap_or(0).min(1);
    tracing::info!("fork_launcher_start model={id} preset={preset} kernel={kernel} slot={slot}");
    // No params: the launcher uses the preset's own settings.
    let v = launcher_post("/api/start", json!({"id": id, "preset": preset, "kernel": kernel, "params": [], "slot": slot})).await?;
    Ok(json(v))
}

async fn launcher_stop(raw: Bytes) -> ApiResult<Response> {
    let slot = serde_json::from_slice::<Value>(&raw).ok().and_then(|b| b.get("slot").and_then(Value::as_u64)).unwrap_or(0).min(1);
    Ok(json(launcher_post("/api/stop", json!({"slot": slot})).await?))
}

/// Voice input on the desktop: the recording goes to the speech server.
async fn transcribe(req: Request) -> ApiResult<Response> {
    let mut mp = Multipart::from_request(req, &()).await.map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut audio: Option<(String, Bytes)> = None;
    let mut lang = String::new();
    while let Some(f) = mp.next_field().await.map_err(|e| ApiError::bad_request(e.to_string()))? {
        match f.name().unwrap_or("") {
            "audio" => {
                let ct = f.content_type().unwrap_or("audio/webm").to_string();
                audio = Some((ct, f.bytes().await.map_err(|e| ApiError::bad_request(e.to_string()))?));
            }
            "lang" => lang = f.text().await.unwrap_or_default(),
            _ => {}
        }
    }
    let (ct, bytes) = audio.ok_or_else(|| ApiError::unprocessable("audio is required"))?;
    let boundary = format!("forkstt{}", uuid::Uuid::new_v4().simple());
    let mut body: Vec<u8> = Vec::with_capacity(bytes.len() + 512);
    let mut text_field = |name: &str, value: &str| {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes());
    };
    text_field("model", "whisper-1");
    text_field("response_format", "json");
    if lang == "ar" || lang == "en" {
        text_field("language", &lang);
    }
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"speech.webm\"\r\nContent-Type: {ct}\r\n\r\n").as_bytes());
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let r = crate::providers::reqwest_client()
        .post(format!("{}/audio/transcriptions", stt_url()))
        .header("content-type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|e| ApiError::new(503, format!("No speech-to-text server on this computer ({}): {e}", stt_url())))?;
    let status = r.status().as_u16();
    let v = r.json::<Value>().await.unwrap_or(Value::Null);
    if status >= 400 {
        return Err(ApiError::new(502, format!("Speech server error {status}: {v}")));
    }
    Ok(json(json!({"text": v.get("text").and_then(Value::as_str).unwrap_or("").trim()})))
}

/// Copies of the chat database: where they are and the newest one.
async fn backup_get() -> ApiResult<Response> {
    Ok(json(crate::fork_backup::status()))
}

/// "Back up now".
async fn backup_post(axum::extract::State(state): axum::extract::State<AppState>) -> ApiResult<Response> {
    let body = crate::fork_backup::backup_now(&state.pool).await.map_err(|e| ApiError::new(500, format!("Couldn't make the copy: {e}")))?;
    Ok(json(body))
}

/// Memory: every page's path, and the text of the pinned ones plus any asked for.
async fn memory_get(q: crate::util::Qs) -> ApiResult<Response> {
    let root = appv3_memory::global_memory_root();
    let read = |rel: &str| appv3_memory::read_page(&root, rel).map(|p| p.content).unwrap_or_default();
    let pages: Vec<Value> = appv3_memory::list_pages(&root);
    let mut body = json!({"user": read("user.md"), "preferences": read("preferences.md"), "pages": pages});
    if let Some(p) = q.opt("page") {
        body["page"] = json!({"path": p, "content": read(&p)});
    }
    Ok(json(body))
}

async fn memory_put(raw: Bytes) -> ApiResult<Response> {
    let b: Value = serde_json::from_slice(&raw).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let page = b.get("page").and_then(Value::as_str).unwrap_or("user.md");
    let content = b.get("content").and_then(Value::as_str).ok_or_else(|| ApiError::unprocessable("content is required"))?;
    appv3_memory::write_page(&appv3_memory::global_memory_root(), page, content, None).await.map_err(|e| ApiError::unprocessable(e.to_string()))?;
    tracing::info!("fork_memory_edited page={page}");
    Ok(json(json!({"ok": true})))
}

// ── Email + calendar assistant ────────────────────────────────────────────
// The password and the private calendar link never leave the computer: GET
// answers with flags, and a PUT with an empty field keeps the stored one.

fn assistant_public(c: &appv3_core::fork_assistant::AssistantConfig) -> Value {
    json!({
        "enabled": c.enabled,
        "imap_host": c.imap_host,
        "imap_port": c.imap_port,
        "imap_user": c.imap_user,
        "has_password": !c.imap_password.is_empty(),
        "has_calendar": !c.ics_url.is_empty(),
        "briefing_times": c.briefing_times,
        "reminder_minutes": c.reminder_minutes,
        "notes": c.notes,
        "session_id": crate::fork_assistant::session_id(),
    })
}

async fn assistant_get() -> ApiResult<Response> {
    Ok(json(assistant_public(&appv3_core::fork_assistant::load())))
}

async fn assistant_put(raw: Bytes) -> ApiResult<Response> {
    use appv3_core::fork_assistant::{self as fa, AssistantConfig};
    let b: Value = serde_json::from_slice(&raw).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let mut c = fa::load();
    let s = |k: &str| b.get(k).and_then(Value::as_str).map(|v| v.trim().to_string());
    if let Some(v) = b.get("enabled").and_then(Value::as_bool) { c.enabled = v; }
    if let Some(v) = s("imap_user") { c.imap_user = v; }
    if let Some(v) = s("imap_host") { c.imap_host = v; }
    if c.imap_host.is_empty() {
        if let Some(h) = AssistantConfig::guess_host(&c.imap_user) { c.imap_host = h.into(); }
    }
    if let Some(v) = b.get("imap_port").and_then(Value::as_u64) { c.imap_port = v as u16; }
    if let Some(v) = s("imap_password").filter(|v| !v.is_empty()) { c.imap_password = v.replace(' ', ""); }
    if b.get("clear_password").and_then(Value::as_bool) == Some(true) { c.imap_password.clear(); }
    if let Some(v) = s("ics_url").filter(|v| !v.is_empty()) { c.ics_url = v; }
    if b.get("clear_calendar").and_then(Value::as_bool) == Some(true) { c.ics_url.clear(); }
    if let Some(arr) = b.get("briefing_times").and_then(Value::as_array) {
        c.briefing_times = arr.iter().filter_map(Value::as_str).map(|t| t.trim().to_string())
            .filter(|t| chrono::NaiveTime::parse_from_str(t, "%H:%M").is_ok()).collect();
    }
    if let Some(v) = b.get("reminder_minutes").and_then(Value::as_i64) { c.reminder_minutes = v.clamp(0, 240); }
    if let Some(v) = b.get("notes").and_then(Value::as_str) { c.notes = v.to_string(); }
    fa::save(&c).map_err(|e| ApiError::unprocessable(e.to_string()))?;
    tracing::info!("fork_assistant_saved enabled={} email={} calendar={}", c.enabled, c.has_email(), c.has_calendar());
    Ok(json(assistant_public(&c)))
}

async fn assistant_test() -> ApiResult<Response> {
    let c = appv3_core::fork_assistant::load();
    let email = if c.has_email() {
        match appv3_tools::fork_mail::list(&c, "INBOX", true, None, 50).await {
            Ok(v) => json!({"ok": true, "unread": v.len()}),
            Err(e) => json!({"ok": false, "error": e}),
        }
    } else { json!({"ok": false, "error": "not set"}) };
    let calendar = if c.has_calendar() {
        match appv3_tools::fork_calendar::fetch(&c.ics_url).await {
            Ok(ics) => {
                let now = chrono::Local::now();
                let n = appv3_tools::fork_calendar::events_between(&ics, now, now + chrono::Duration::days(7)).len();
                json!({"ok": true, "events_7d": n})
            }
            Err(e) => json!({"ok": false, "error": e}),
        }
    } else { json!({"ok": false, "error": "not set"}) };
    Ok(json(json!({"email": email, "calendar": calendar})))
}

async fn assistant_brief() -> ApiResult<Response> {
    crate::fork_assistant::brief_now().await.map_err(ApiError::unprocessable)?;
    Ok(json(json!({"ok": true, "session_id": crate::fork_assistant::session_id()})))
}
