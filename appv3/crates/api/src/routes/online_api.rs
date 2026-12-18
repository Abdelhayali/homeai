//! Fork: the model on this PC as an OpenAI-compatible API, behind one key, on HomeAI's own address (the network
//! listener and its Cloudflare tunnel). Same routes as the separate relay (`relay-server/src/online.rs`), so an
//! Online-access laptop can use this address too:
//!
//! - `/llm/{*rest}` -> `FORK_LLM_URL` (default `http://127.0.0.1:8899`): `https://<tunnel>/llm/v1` is the API base
//!   URL, e.g. `/llm/v1/chat/completions`, `/llm/v1/models`.
//! - `/launcher/{*rest}` -> `FORK_LAUNCHER_URL` (default `http://127.0.0.1:7860`).
//!
//! Not under `/api`, so the access-key middleware lets it through; each request must send
//! `Authorization: Bearer <key>` with the key from `online-key.txt` (Settings > Computer, or the network card).
//! An Online-access laptop serves nothing here (its model is the main PC's).

use crate::AppState;
use axum::body::Body;
use axum::extract::{Path, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use futures::StreamExt;
use std::time::Duration;

const MAX_BODY: usize = 256 << 20;

fn client() -> &'static reqwest::Client {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().expect("http client"))
}

fn allowed(h: &HeaderMap) -> bool {
    if appv3_core::fork_policy::online_main().is_some() {
        return false;
    }
    let Ok(want) = appv3_core::fork_policy::online_key(false) else { return false };
    let got = h
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .or_else(|| h.get("x-api-key").and_then(|v| v.to_str().ok()))
        .unwrap_or("")
        .trim();
    want.len() >= 16 && appv3_core::auth::constant_time_eq(got, &want)
}

fn target(var: &str, default: &str) -> String {
    std::env::var(var).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| default.to_string())
}

fn cors(r: &mut Response) {
    let h = r.headers_mut();
    h.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    h.insert("access-control-allow-headers", HeaderValue::from_static("authorization, content-type, x-api-key"));
    h.insert("access-control-allow-methods", HeaderValue::from_static("GET, POST, OPTIONS"));
}

async fn forward(base: String, rest: String, req: Request) -> Response {
    if req.method() == axum::http::Method::OPTIONS {
        let mut r = StatusCode::NO_CONTENT.into_response();
        cors(&mut r);
        return r;
    }
    if !allowed(req.headers()) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut r = (StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({"error": {"message": "wrong or missing API key", "type": "invalid_api_key"}}))).into_response();
        cors(&mut r);
        return r;
    }
    let query = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
    let url = format!("{}/{}{}", base.trim_end_matches('/'), rest.trim_start_matches('/'), query);
    let method = req.method().clone();
    let ctype = req.headers().get("content-type").cloned();
    let accept = req.headers().get("accept").cloned();
    let body = match axum::body::to_bytes(req.into_body(), MAX_BODY).await {
        Ok(b) => b,
        Err(e) => return (StatusCode::PAYLOAD_TOO_LARGE, e.to_string()).into_response(),
    };
    let mut out = client().request(method, &url).body(body);
    if let Some(c) = ctype {
        out = out.header("content-type", c);
    }
    if let Some(a) = accept {
        out = out.header("accept", a);
    }
    let resp = match out.send().await {
        Ok(r) => r,
        Err(e) => {
            let mut r = (StatusCode::BAD_GATEWAY, axum::Json(serde_json::json!({"error": {"message": format!("no model is running on this PC ({e})"), "type": "server_error"}}))).into_response();
            cors(&mut r);
            return r;
        }
    };
    let status = resp.status();
    let rtype = resp.headers().get("content-type").cloned();
    let stream = resp.bytes_stream().map(|c| c.map_err(std::io::Error::other));
    let mut r = Response::new(Body::from_stream(stream));
    *r.status_mut() = status;
    if let Some(t) = rtype {
        r.headers_mut().insert("content-type", t);
    }
    // Server-sent events pass through Cloudflare without buffering.
    r.headers_mut().insert("cache-control", HeaderValue::from_static("no-cache"));
    r.headers_mut().insert("x-accel-buffering", HeaderValue::from_static("no"));
    cors(&mut r);
    r
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/llm/{*rest}", any(|Path(rest): Path<String>, req: Request| async move { forward(target("FORK_LLM_URL", "http://127.0.0.1:8899"), rest, req).await }))
        .route(
            "/launcher/{*rest}",
            any(|Path(rest): Path<String>, req: Request| async move { forward(target("FORK_LAUNCHER_URL", "http://127.0.0.1:7860"), rest, req).await }),
        )
}
