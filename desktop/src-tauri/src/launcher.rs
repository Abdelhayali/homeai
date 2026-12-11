//! Fork: Rafiq runs the DualGPU model launcher itself, so one app starts everything.
//!
//! At startup, if nothing answers on the launcher's port (7860), Rafiq starts `gui\launcher.py --no-browser`
//! from the DualGPU folder (`FORK_LAUNCHER_DIR`, default `D:\DualGPU`) with the same Python `START-GUI.bat`
//! picks. The launcher keeps running when Rafiq quits, so a loaded model is not cut off.
//! View > Model Launcher opens the launcher's page in a Rafiq window.

use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const MENU_LAUNCHER: &str = "fork_model_launcher";
const PORT: u16 = 7860;
const LABEL: &str = "model-launcher";

fn root() -> PathBuf {
    std::env::var_os("FORK_LAUNCHER_DIR").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"D:\DualGPU"))
}

fn python(root: &std::path::Path) -> PathBuf {
    [root.join(r"runtime\python\python.exe"), PathBuf::from(r"D:\V100-LLM\runtime\python\python.exe")]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("python"))
}

fn up() -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], PORT)), Duration::from_millis(400)).is_ok()
}

/// Start the launcher unless it already runs; waits up to 30 s for it to answer. Blocking.
pub fn ensure() -> Result<(), String> {
    if up() {
        return Ok(());
    }
    let root = root();
    let script = root.join(r"gui\launcher.py");
    if !script.is_file() {
        return Err(format!("no launcher at {}", script.display()));
    }
    let py = python(&root);
    let mut cmd = std::process::Command::new(&py);
    cmd.arg(&script).arg("--no-browser").current_dir(&root).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window; outside Rafiq's job so it outlives the app.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB | DETACHED_PROCESS);
    }
    let spawned = cmd.spawn().or_else(|e| {
        // Breakaway is refused inside a job that forbids it: start it plainly.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            log::warn!("launcher: start with breakaway failed ({e}), retrying");
            cmd.creation_flags(0x0800_0000);
            cmd.spawn()
        }
        #[cfg(not(windows))]
        Err(e)
    });
    let child = spawned.map_err(|e| format!("could not start {} {}: {e}", py.display(), script.display()))?;
    log::info!("launcher: started pid={} python={}", child.id(), py.display());
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(30) {
        if up() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("the launcher did not answer within 30 s".into())
}

/// At app start, in the background.
pub fn start(_app: &AppHandle) {
    std::thread::spawn(|| match ensure() {
        Ok(()) => log::info!("launcher: ready on 127.0.0.1:{PORT}"),
        Err(e) => log::warn!("launcher: {e}"),
    });
}

/// View > Model Launcher: the launcher's page in a Rafiq window.
pub fn open(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = tauri::async_runtime::spawn_blocking(ensure).await.unwrap_or_else(|e| Err(e.to_string())) {
            log::error!("launcher: {e}");
        }
        let url = format!("http://127.0.0.1:{PORT}/").parse().expect("launcher url");
        if let Err(e) = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(url)).title("Rafiq - Model Launcher").inner_size(1280.0, 860.0).build() {
            log::error!("launcher: window: {e}");
        }
    });
}
