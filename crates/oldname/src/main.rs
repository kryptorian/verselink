//! The app was called "SC Telemetry Dashboard" up to 0.4.86 and "VerseDeck" up to 0.4.110. Those
//! versions restart into a program with that name after an update, and players have shortcuts to it.
//! This small program ships under both old names and only starts VerseLink.exe next to it, with the
//! same arguments.
#![windows_subsystem = "windows"]
use std::process::{Command, ExitCode};

const PROGRAM: &str = if cfg!(windows) { "VerseLink.exe" } else { "VerseLink" };

fn main() -> ExitCode {
    let started = std::env::current_exe().and_then(|exe| {
        let program = exe.with_file_name(PROGRAM);
        Command::new(program).args(std::env::args_os().skip(1)).spawn()
    });
    match started {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            tell(&format!("Couldn't open {PROGRAM} ({e}).\n\nThis app is now called VerseLink. Keep all files from its zip in one folder and start {PROGRAM} there."));
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn tell(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(owner: *mut core::ffi::c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("VerseLink"));
    const ICON_ERROR: u32 = 0x10;
    // SAFETY: both strings end in a zero and live until the call returns; no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), ICON_ERROR) };
}

#[cfg(not(windows))]
fn tell(text: &str) {
    eprintln!("{text}");
}
