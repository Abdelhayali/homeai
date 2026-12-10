//! openagentd-relay: a self-hosted replacement for api.openagentd.dev and
//! account.openagentd.dev (fork). One server holds the device API, the relay
//! WebSockets and the account page that approves device sign-ins.
//!
//! Environment:
//! - `RELAY_ADMIN_PASSWORD` (required, 12+ characters): approves sign-ins on /device.
//! - `RELAY_BIND` (default `0.0.0.0:8787`).
//! - `RELAY_STATE` (default `relay-state.json`): accounts, devices and rosters.
//! - `RELAY_ONLINE_KEY_FILE` (fork): key for `/llm` and `/launcher`, see `online.rs`.
//!
//! Traffic between devices stays end-to-end encrypted (Noise, keyed to the
//! account's signed device list); this server only forwards it.

mod cloud;
mod online;
mod relay;

use axum::extract::{Form, Query, State};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;
use subtle::ConstantTimeEq;

#[derive(Clone)]
struct Admin {
    fake: cloud::Fake,
    password: String,
}

fn load(fake: &cloud::Fake, path: &PathBuf) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    match serde_json::from_str::<HashMap<String, cloud::Account>>(&text) {
        Ok(accounts) => {
            let n = accounts.len();
            fake.0.lock().unwrap_or_else(|e| e.into_inner()).accounts = accounts;
            println!("loaded {n} account(s) from {}", path.display());
        }
        Err(e) => eprintln!("could not read {}: {e} (starting empty)", path.display()),
    }
}

fn snapshot(fake: &cloud::Fake) -> String {
    let s = fake.0.lock().unwrap_or_else(|e| e.into_inner());
    serde_json::to_string_pretty(&s.accounts).unwrap_or_default()
}

fn save(path: &PathBuf, text: &str) {
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn page(title: &str, body: &str) -> Html<String> {
    Html(format!(
        "<!doctype html><html><head><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>{t}</title>\
<style>body{{font-family:system-ui,sans-serif;max-width:28rem;margin:3rem auto;padding:0 1rem}}input,button{{font-size:1.1rem;padding:.5rem;margin:.3rem 0;width:100%}}code{{font-size:1.4rem}}</style>\
</head><body><h1>{t}</h1>{body}</body></html>",
        t = esc(title)
    ))
}

async fn home() -> Html<String> {
    page("OpenAgentd relay", "<p>This is a private, self-hosted OpenAgentd relay. Sign-in codes are approved at <a href='/device'>/device</a>.</p>")
}

async fn device_page(Query(q): Query<HashMap<String, String>>) -> Html<String> {
    let code = q.get("code").cloned().unwrap_or_default();
    let code = if openagentd_cloud::endpoints::valid_user_code(&code) { code } else { String::new() };
    page(
        "Approve a device",
        &format!(
            "<form method=post action=/device><label>Code shown on the device</label><input name=code value=\"{}\" placeholder=XXXX-XXXX required>\
<label>Admin password</label><input name=password type=password required autocomplete=current-password>\
<button name=action value=approve>Approve</button><button name=action value=deny>Deny</button></form>",
            esc(&code)
        ),
    )
}

async fn device_post(State(a): State<Admin>, Form(f): Form<HashMap<String, String>>) -> Response {
    let pw = f.get("password").map(String::as_str).unwrap_or("");
    if pw.as_bytes().ct_eq(a.password.as_bytes()).unwrap_u8() != 1 {
        tokio::time::sleep(Duration::from_secs(2)).await;
        return page("Wrong password", "<p>Nothing was approved. <a href='/device'>Try again</a>.</p>").into_response();
    }
    let code = f.get("code").map(|c| c.trim().to_ascii_uppercase()).unwrap_or_default();
    if !openagentd_cloud::endpoints::valid_user_code(&code) {
        return page("Not a code", "<p>Codes look like XXXX-XXXX.</p>").into_response();
    }
    let exists = a.fake.0.lock().unwrap_or_else(|e| e.into_inner()).codes.values().any(|r| r.user_code == code && r.status == cloud::CodeStatus::Pending);
    if !exists {
        return page("Code not found", "<p>That code is unknown, used or expired. Show a new one on the device.</p>").into_response();
    }
    if f.get("action").map(String::as_str) == Some("deny") {
        a.fake.set_code(&code, cloud::CodeStatus::Denied);
        return page("Denied", "<p>The device was not added.</p>").into_response();
    }
    // One person, one account: the first approval creates it.
    let account = {
        let existing = a.fake.0.lock().unwrap_or_else(|e| e.into_inner()).accounts.keys().next().cloned();
        existing.unwrap_or_else(|| a.fake.new_account())
    };
    a.fake.approve(&code, &account);
    page("Approved", "<p>The device is signed in. You can close this page.</p>").into_response()
}

#[tokio::main]
async fn main() {
    let password = std::env::var("RELAY_ADMIN_PASSWORD").unwrap_or_default();
    if password.chars().count() < 12 {
        eprintln!("set RELAY_ADMIN_PASSWORD (12+ characters): it approves device sign-ins");
        std::process::exit(2);
    }
    let bind = std::env::var("RELAY_BIND").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let state = PathBuf::from(std::env::var("RELAY_STATE").unwrap_or_else(|_| "relay-state.json".into()));
    let fake = cloud::Fake::new();
    load(&fake, &state);
    {
        let fake = fake.clone();
        let state = state.clone();
        tokio::spawn(async move {
            let mut last = snapshot(&fake);
            loop {
                tokio::time::sleep(Duration::from_secs(3)).await;
                let now = snapshot(&fake);
                if now != last {
                    save(&state, &now);
                    last = now;
                }
            }
        });
    }
    let admin = Router::new().route("/", get(home)).route("/device", get(device_page).post(device_post)).with_state(Admin { fake: fake.clone(), password });
    let app = fake.router().merge(admin).merge(online::router()).layer(tower_http::catch_panic::CatchPanicLayer::new());
    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap_or_else(|e| {
        eprintln!("cannot listen on {bind}: {e}");
        std::process::exit(1)
    });
    println!("openagentd-relay listening on {bind} (state {})", state.display());
    axum::serve(listener, app).await.unwrap();
}
