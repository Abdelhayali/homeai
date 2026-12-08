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
}

fn launcher_url() -> String {
    std::env::var("FORK_LAUNCHER_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "http://127.0.0.1:7860".into()).trim_end_matches('/').to_string()
}

fn stt_url() -> String {
    std::env::var("FORK_STT_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "http://127.0.0.1:8090/v1".into()).trim_end_matches('/').to_string()
}

fn unreachable(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(502, format!("The DualGPU launcher is not running on this computer (start START-GUI.bat): {e}"))
}

async fn launcher_get(path: &str) -> ApiResult<Value> {
    let r = crate::providers::reqwest_client().get(format!("{}{path}", launcher_url())).timeout(Duration::from_secs(15)).send().await.map_err(unreachable)?;
    r.json::<Value>().await.map_err(unreachable)
}

async fn launcher_post(path: &str, body: Value) -> ApiResult<Value> {
    let r = crate::providers::reqwest_client().post(format!("{}{path}", launcher_url())).json(&body).timeout(Duration::from_secs(60)).send().await.map_err(unreachable)?;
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
            let installed = id.as_str().and_then(|i| status.get(i)).and_then(|s| s.get("files")).and_then(Value::as_array).map(|f| f.iter().all(|x| x.get("have").and_then(Value::as_bool).unwrap_or(false))).unwrap_or(true);
            let presets: Vec<Value> = m
                .get("presets")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|p| json!({"id": p.get("id"), "name": p.get("name"), "kernel": p.get("kernel"), "bench": p.get("bench")}))
                .collect();
            json!({"id": id, "name": m.get("name"), "desc": m.get("desc"), "installed": installed, "presets": presets})
        })
        .collect();
    Ok(json(json!({"models": models, "default_model": v.pointer("/catalog/default_model")})))
}

async fn launcher_start(raw: Bytes) -> ApiResult<Response> {
    let b: Value = serde_json::from_slice(&raw).map_err(|e| ApiError::bad_request(e.to_string()))?;
    let field = |k: &str| b.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from).ok_or_else(|| ApiError::unprocessable(format!("{k} is required")));
    let (id, preset, kernel) = (field("id")?, field("preset")?, field("kernel")?);
    tracing::info!("fork_launcher_start model={id} preset={preset} kernel={kernel}");
    // No params: the launcher uses the preset's own settings.
    let v = launcher_post("/api/start", json!({"id": id, "preset": preset, "kernel": kernel, "params": []})).await?;
    Ok(json(v))
}

async fn launcher_stop() -> ApiResult<Response> {
    Ok(json(launcher_post("/api/stop", json!({})).await?))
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
