//! Fork: "Online access" for a second computer (a laptop running its own Rafiq): the model server and the
//! DualGPU launcher on this PC, behind one key. Only plain HTTP to this machine's own 127.0.0.1 ports.
//!
//! - `/llm/{*rest}` -> `RELAY_LLM_URL` (default `http://127.0.0.1:8899`), e.g. `/llm/v1/chat/completions`.
//! - `/launcher/{*rest}` -> `RELAY_LAUNCHER_URL` (default `http://127.0.0.1:7860`), e.g. `/launcher/api/catalog`.
//!
//! The key is the text of `RELAY_ONLINE_KEY_FILE` (written by the main PC's Rafiq, Settings > Computer), read on
//! each request so a new key works at once; no file or an empty one turns the routes off.
//! Requests send it as `Authorization: Bearer <key>`.

use axum::body::Body;
use axum::extract::{Path, Request};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt;
use std::sync::OnceLock;
use std::time::Duration;
use subtle::ConstantTimeEq;

const MAX_BODY: usize = 256 << 20;

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().expect("http client"))
}

fn key() -> Option<String> {
    let path = std::env::var("RELAY_ONLINE_KEY_FILE").ok().filter(|s| !s.is_empty())?;
    let k = std::fs::read_to_string(path).ok()?.trim().to_string();
    (k.len() >= 16).then_some(k)
}

fn allowed(h: &HeaderMap) -> bool {
    let Some(want) = key() else { return false };
    let got = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    got.as_bytes().ct_eq(want.as_bytes()).unwrap_u8() == 1
}

async fn forward(base: String, rest: String, req: Request) -> Response {
    if !allowed(req.headers()) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        return (StatusCode::UNAUTHORIZED, "online access: wrong or missing key").into_response();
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
        Err(e) => return (StatusCode::BAD_GATEWAY, format!("the PC's server did not answer: {e}")).into_response(),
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
    r
}

fn target(var: &str, default: &str) -> String {
    std::env::var(var).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| default.to_string())
}

pub fn router() -> Router {
    Router::new()
        .route("/llm/{*rest}", any(|Path(rest): Path<String>, req: Request| async move { forward(target("RELAY_LLM_URL", "http://127.0.0.1:8899"), rest, req).await }))
        .route(
            "/launcher/{*rest}",
            any(|Path(rest): Path<String>, req: Request| async move { forward(target("RELAY_LAUNCHER_URL", "http://127.0.0.1:7860"), rest, req).await }),
        )
}
