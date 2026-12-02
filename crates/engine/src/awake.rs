// Keeps the computer from sleeping while an agent works on it. The screen can still turn off.

use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};

pub fn set(on: bool) {
    static TX: OnceLock<Sender<bool>> = OnceLock::new();
    let tx = TX.get_or_init(|| {
        let (tx, rx) = channel();
        std::thread::spawn(move || hold(rx));
        tx
    });
    let _ = tx.send(on);
}

#[cfg(windows)]
fn hold(rx: Receiver<bool>) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_REQUIRED: u32 = 0x0000_0001;
    // Windows drops the request when the thread that made it ends, so this one thread holds it
    for on in rx {
        let flags = if on {
            CONTINUOUS | SYSTEM_REQUIRED
        } else {
            CONTINUOUS
        };
        unsafe { SetThreadExecutionState(flags) };
    }
}

#[cfg(not(windows))]
fn hold(rx: Receiver<bool>) {
    let mut caffeinate: Option<std::process::Child> = None;
    for on in rx {
        if on && caffeinate.is_none() {
            // -w ends it with this process, so a crash never leaves the Mac awake
            caffeinate = std::process::Command::new("caffeinate")
                .args(["-i", "-w", &std::process::id().to_string()])
                .spawn()
                .ok();
        } else if !on && let Some(mut c) = caffeinate.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}
