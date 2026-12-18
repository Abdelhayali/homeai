//! Fork: the computer does not go to sleep while an agent works.
//!
//! The page says "working" every minute while a turn runs. Windows keeps a
//! sleep request per thread, so one thread owns it: it asks the system to
//! stay awake (the screen may still turn off) and lets go when the page says
//! the work ended, or says nothing for three minutes (a reloaded or closed
//! page never leaves the computer awake).

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// How long one "working" lasts without another.
const HOLD: Duration = Duration::from_secs(180);

fn sender() -> &'static Mutex<Sender<bool>> {
    static S: OnceLock<Mutex<Sender<bool>>> = OnceLock::new();
    S.get_or_init(|| {
        let (tx, rx) = channel::<bool>();
        std::thread::Builder::new()
            .name("keep-awake".into())
            .spawn(move || {
                let mut awake = false;
                loop {
                    let want = if awake {
                        match rx.recv_timeout(HOLD) {
                            Ok(on) => on,
                            Err(RecvTimeoutError::Timeout) => false,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match rx.recv() {
                            Ok(on) => on,
                            Err(_) => break,
                        }
                    };
                    if want != awake {
                        set(want);
                        awake = want;
                    }
                }
                set(false);
            })
            .expect("keep-awake thread");
        Mutex::new(tx)
    })
}

#[cfg(windows)]
fn set(on: bool) {
    use windows::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
    let flags = if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: a plain system call with constant flags.
    unsafe { SetThreadExecutionState(flags) };
    log::info!("keep_awake: {}", if on { "on" } else { "off" });
}

#[cfg(not(windows))]
fn set(_on: bool) {}

/// The page reports that an agent works (`on`, repeated every minute) or
/// that the work ended.
#[tauri::command]
pub fn fork_keep_awake(on: bool) {
    let _ = sender().lock().map(|tx| tx.send(on));
}
