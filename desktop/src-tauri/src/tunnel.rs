//! Fork: a Cloudflare quick tunnel to the network-access listener, so a phone
//! reaches this computer from anywhere over HTTPS. The app ships
//! `cloudflared.exe` next to the sidecar (`sidecar/bin`). The tunnel's public
//! address goes into the connect QR code with the access key.
//!
//! One tunnel at a time. Its process id is kept in `cloudflared.pid` so a
//! tunnel left behind by a crash is stopped on the next start.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tokio::io::{AsyncBufReadExt, BufReader};

struct Running {
    port: u16,
    child: tokio::process::Child,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
static PUBLIC_URL: Mutex<Option<String>> = Mutex::new(None);

/// The tunnel's `https://….trycloudflare.com` address, once it is up.
pub fn public_url() -> Option<String> {
    PUBLIC_URL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn binary(app: &AppHandle) -> Option<PathBuf> {
    let name = if cfg!(windows) { "cloudflared.exe" } else { "cloudflared" };
    let bundled = app.path().resource_dir().ok()?.join("sidecar").join("bin").join(name);
    if bundled.exists() {
        return Some(bundled);
    }
    which_in_path(name)
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(name)).find(|p| p.exists())
}

fn pid_file(app: &AppHandle) -> Option<PathBuf> {
    crate::config::app_config_file(app, "cloudflared.pid").ok()
}

fn kill_pid(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/F"]).creation_flags(0x0800_0000).output();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("kill").arg(pid.to_string()).output();
    }
}

/// Stops the tunnel (network access off, or the app quits).
pub fn stop(app: &AppHandle) {
    if let Some(mut r) = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = r.child.start_kill();
    }
    *PUBLIC_URL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if let Some(p) = pid_file(app) {
        let _ = std::fs::remove_file(p);
    }
}

/// Starts the tunnel to `127.0.0.1:port` unless one already runs there.
/// Returns at once; the address appears in [`public_url`] within seconds.
pub fn ensure(app: &AppHandle, port: u16) {
    {
        let mut g = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(r) = g.as_mut() {
            let alive = matches!(r.child.try_wait(), Ok(None));
            if alive && r.port == port {
                return;
            }
            let _ = r.child.start_kill();
            *g = None;
        }
    }
    *PUBLIC_URL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    // A tunnel a crashed run left behind.
    if let Some(p) = pid_file(app) {
        if let Some(pid) = std::fs::read_to_string(&p).ok().and_then(|s| s.trim().parse::<u32>().ok()) {
            kill_pid(pid);
        }
    }
    let Some(bin) = binary(app) else {
        log::warn!("tunnel_no_cloudflared");
        return;
    };
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(["tunnel", "--no-autoupdate", "--url", &format!("http://127.0.0.1:{port}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("tunnel_spawn_failed error={e}");
            return;
        }
    };
    if let (Some(p), Some(pid)) = (pid_file(app), child.id()) {
        let _ = std::fs::write(p, pid.to_string());
    }
    let stderr = child.stderr.take();
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Running { port, child });
    log::info!("tunnel_started port={port}");
    if let Some(stderr) = stderr {
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(url) = find_url(&line) {
                    log::info!("tunnel_ready url={url}");
                    *PUBLIC_URL.lock().unwrap_or_else(|e| e.into_inner()) = Some(url.clone());
                    if let Some((fixed, secret)) = fixed_address() {
                        tauri::async_runtime::spawn(register_fixed(fixed, secret, url));
                    }
                }
            }
        });
    }
    // A tunnel that dies is started again while network access stays on.
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            let dead = {
                let mut g = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
                match g.as_mut() {
                    None => return,
                    Some(r) if r.port != port => return,
                    Some(r) => !matches!(r.child.try_wait(), Ok(None)),
                }
            };
            if dead {
                log::warn!("tunnel_exited_restarting port={port}");
                ensure(&app, port);
                return;
            }
        }
    });
}

/// Fork: an optional fixed address (a free Cloudflare Worker on workers.dev, see D:\\rafiq-fixed-url)
/// that forwards to the current quick tunnel. `fixed-url.txt` holds its address and
/// `fixed-url-secret.txt` the secret it accepts, both in `~/.config/openagentd-fork`.
fn fixed_address() -> Option<(String, String)> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let dir = PathBuf::from(home).join(".config").join("openagentd-fork");
    let url = std::fs::read_to_string(dir.join("fixed-url.txt")).ok()?.trim().trim_end_matches('/').to_string();
    let secret = std::fs::read_to_string(dir.join("fixed-url-secret.txt")).ok()?.trim().to_string();
    (url.starts_with("https://") && !secret.is_empty()).then_some((url, secret))
}

/// Points the fixed address at the new tunnel; once it answers, the fixed address is the one shown and put in the QR code.
async fn register_fixed(fixed: String, secret: String, tunnel: String) {
    let client = reqwest::Client::new();
    for attempt in 0..10u64 {
        let res = client
            .post(format!("{fixed}/_rafiq/target"))
            .header("x-rafiq-secret", &secret)
            .json(&serde_json::json!({ "url": tunnel }))
            .timeout(Duration::from_secs(20))
            .send()
            .await;
        match res {
            Ok(r) if r.status().is_success() => {
                let mut g = PUBLIC_URL.lock().unwrap_or_else(|e| e.into_inner());
                if g.as_deref() == Some(tunnel.as_str()) {
                    *g = Some(fixed.clone());
                }
                log::info!("tunnel_fixed_address url={fixed}");
                return;
            }
            Ok(r) => log::warn!("tunnel_fixed_address_refused status={}", r.status()),
            Err(e) => log::warn!("tunnel_fixed_address_failed error={e}"),
        }
        tokio::time::sleep(Duration::from_secs(5 + attempt * 5)).await;
    }
}

fn find_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest.find(|c: char| c.is_whitespace() || c == '|' || c == '"').unwrap_or(rest.len());
    let url = &rest[..end];
    url.ends_with(".trycloudflare.com").then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::find_url;

    #[test]
    fn finds_the_quick_tunnel_address() {
        let l = "2026-12-06T00:00:00Z INF |  https://percent-findarticles-voting-dairy.trycloudflare.com                    |";
        assert_eq!(find_url(l).as_deref(), Some("https://percent-findarticles-voting-dairy.trycloudflare.com"));
        assert_eq!(find_url("INF see https://developers.cloudflare.com/x"), None);
    }
}
