//! Fork: HomeAI carries the DualGPU model launcher, so one app starts everything on any PC.
//!
//! The launcher (its Python code, catalog, configs and a portable Python) is installed with HomeAI in
//! `sidecar\launcher`. Models and engines are not: they live in a data folder and download on first use from the
//! launcher's page. Data folder: `FORK_LAUNCHER_DATA`, else `D:\DualGPU` where it exists (the main PC), else
//! `D:\HomeAIData` when there is a D: drive, else `C:\HomeAIData` (an older `RafiqData` is kept).
//! The launcher runs from a copy in the user's folder (`~\.config\openagentd-fork\launcher`), made from the
//! installed one when HomeAI is installed or updated. That copy can be edited without admin rights or a rebuild
//! (new presets: catalog.json and configs\ are read on every request; gui\ code needs a launcher restart).
//! At startup, if nothing answers on the launcher's port (7860), HomeAI starts it. The launcher keeps running when
//! HomeAI quits, so a loaded model is not cut off. View > Model Launcher opens its page in a HomeAI window.

use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const MENU_LAUNCHER: &str = "fork_model_launcher";
const PORT: u16 = 7860;
const LABEL: &str = "model-launcher";

/// The installed launcher folder (set once at app start from the resource dir).
static BUNDLED: OnceLock<PathBuf> = OnceLock::new();
/// HomeAI's version: the user's copy is refreshed from the installed one when it changes.
static VERSION: OnceLock<String> = OnceLock::new();

/// The user's own, writable copy of the launcher.
fn live_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join(".config").join("openagentd-fork").join("launcher"))
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type()?.is_dir() {
            if e.file_name() != "__pycache__" {
                copy_tree(&src, &dst)?;
            }
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Copy the installed launcher (code, catalog, configs, tools; not the Python runtime) to the user's folder once per
/// HomeAI version. Returns the user's copy when it is usable.
fn sync_live(bundle: &Path) -> Option<PathBuf> {
    let live = live_dir()?;
    let stamp = live.join(".rafiq-version");
    let ver = VERSION.get().cloned().unwrap_or_default();
    let fresh = std::fs::read_to_string(&stamp).map(|v| v.trim() == ver).unwrap_or(false) && live.join(r"gui\launcher.py").is_file();
    if !fresh {
        let res = (|| -> std::io::Result<()> {
            for d in ["gui", "configs", "tools"] {
                if bundle.join(d).is_dir() {
                    copy_tree(&bundle.join(d), &live.join(d))?;
                }
            }
            std::fs::copy(bundle.join("catalog.json"), live.join("catalog.json"))?;
            std::fs::write(&stamp, &ver)
        })();
        match res {
            Ok(()) => log::info!("launcher: copied {} to {} ({ver})", bundle.display(), live.display()),
            Err(e) => {
                log::warn!("launcher: could not copy to {}: {e}", live.display());
                return None;
            }
        }
    }
    live.join(r"gui\launcher.py").is_file().then_some(live)
}

/// The launcher code, model list and configs: HomeAI's own copy (updated with HomeAI), else (a dev build) the DualGPU
/// folder. The data folder only holds models and engines.
fn code_dir() -> PathBuf {
    if let Some(dir) = BUNDLED.get().filter(|d| d.join(r"gui\launcher.py").is_file()) {
        return sync_live(dir).unwrap_or_else(|| dir.clone());
    }
    std::env::var_os("FORK_LAUNCHER_DIR").filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"D:\DualGPU"))
}

/// Where models and engines go.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("FORK_LAUNCHER_DATA").filter(|s| !s.is_empty()) {
        return PathBuf::from(d);
    }
    let main = PathBuf::from(r"D:\DualGPU");
    if main.join("models").is_dir() {
        return main;
    }
    // A `RafiqData` folder from before the rename keeps being used.
    let drive = if Path::new(r"D:\").is_dir() { r"D:\" } else { r"C:\" };
    let old = PathBuf::from(drive).join("RafiqData");
    if old.is_dir() {
        return old;
    }
    PathBuf::from(drive).join("HomeAIData")
}

fn python(code: &Path) -> PathBuf {
    [code.join(r"runtime\python\python.exe"), PathBuf::from(r"D:\V100-LLM\runtime\python\python.exe")]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("python"))
}

fn up() -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], PORT)), Duration::from_millis(400)).is_ok()
}

/// A launcher already running can be slow to accept (busy PC, app start): ask a few times before starting another.
/// (The launcher itself also refuses to share its port, so a second one exits.)
fn up_patient() -> bool {
    (0..5).any(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(600));
        }
        TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], PORT)), Duration::from_secs(2)).is_ok()
    })
}

/// Start the launcher unless it already runs; waits up to 30 s for it to answer. Blocking.
pub fn ensure() -> Result<(), String> {
    if up_patient() {
        return Ok(());
    }
    let code = code_dir();
    let script = code.join(r"gui\launcher.py");
    if !script.is_file() {
        return Err(format!("no launcher at {}", script.display()));
    }
    let data = data_dir();
    let _ = std::fs::create_dir_all(&data);
    // the portable Python stays in the install folder
    let py = python(BUNDLED.get().filter(|d| d.join("runtime").is_dir()).unwrap_or(&code));
    let mut cmd = std::process::Command::new(&py);
    cmd.arg(&script).arg("--no-browser").current_dir(&data).env("DUALGPU_DATA", &data).env("PYTHONIOENCODING", "utf-8").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window; outside HomeAI's job so it outlives the app.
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
    log::info!("launcher: started pid={} python={} data={}", child.id(), py.display(), data.display());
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
pub fn start(app: &AppHandle) {
    if let Ok(res) = app.path().resource_dir() {
        let _ = BUNDLED.set(res.join("sidecar").join("launcher"));
    }
    let _ = VERSION.set(app.package_info().version.to_string());
    std::thread::spawn(|| match ensure() {
        Ok(()) => log::info!("launcher: ready on 127.0.0.1:{PORT}"),
        Err(e) => log::warn!("launcher: {e}"),
    });
}

/// The chat's "Open Models" on a local model: the same launcher window.
#[tauri::command]
pub fn fork_open_launcher(app: AppHandle) {
    open(&app);
}

/// View > Model Launcher: the launcher's page in a HomeAI window.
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
        if let Err(e) = WebviewWindowBuilder::new(&app, LABEL, WebviewUrl::External(url)).title("HomeAI - Model Launcher").inner_size(1280.0, 860.0).build() {
            log::error!("launcher: window: {e}");
        }
    });
}
