//! Tries `front` on Windows with a stand-in for the game: a window that holds the mouse while it is
//! in front. Run it once with no arguments; it starts its own "game".
#[cfg(windows)]
fn main() {
    use std::{process::Command, thread::sleep, time::Duration};
    use scdash_winvoice::front;
    use windows::{core::w, Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*}};
    static GAME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    unsafe extern "system" fn wp(h: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if m == WM_ACTIVATE && GAME.load(std::sync::atomic::Ordering::Relaxed) {
                let r = RECT { left: 10, top: 10, right: 12, bottom: 12 };
                let _ = ClipCursor((a.0 & 0xFFFF != 0).then_some(&r as *const _));
            }
            DefWindowProcW(h, m, a, l)
        }
    }
    let pump = |ms: u64| unsafe {
        let end = std::time::Instant::now() + Duration::from_millis(ms);
        let mut m = MSG::default();
        while std::time::Instant::now() < end {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            sleep(Duration::from_millis(5));
        }
    };
    let make = |x: i32, ex| unsafe {
        let module = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wp), hInstance: module, lpszClassName: w!("t"), ..Default::default() });
        CreateWindowExW(ex, w!("t"), w!("t"), WS_POPUP | WS_VISIBLE, x, 100, 200, 100, None, None, Some(module), None).unwrap()
    };
    if std::env::args().nth(1).as_deref() == Some("game") {
        GAME.store(true, std::sync::atomic::Ordering::Relaxed);
        let h = make(0, WINDOW_EX_STYLE(0));
        unsafe { let _ = SetForegroundWindow(h); }
        pump(6000);
        return;
    }
    let (a, b) = (make(300, WS_EX_TOPMOST | WS_EX_NOACTIVATE), make(600, WS_EX_TOPMOST | WS_EX_NOACTIVATE));
    let mut game = Command::new(std::env::current_exe().unwrap()).arg("game").spawn().unwrap();
    pump(2500);
    let state = || unsafe { let mut p = POINT::default(); let _ = GetCursorPos(&mut p); let mut r = RECT::default(); let _ = GetClipCursor(&mut r); (GetForegroundWindow(), (p.x, p.y), r.right - r.left) };
    let before = state();
    assert!(before.0 != a && before.0 != b && before.2 == 2, "the game holds the mouse: {before:?}");
    assert!(front::take(a.0 as isize));
    pump(500);
    let s = state();
    assert!(s.0 == a && s.1 == (400, 150) && s.2 > 100, "overlay in front, mouse free and on it: {s:?}");
    assert!(front::take(b.0 as isize));
    pump(200);
    assert!(state().0 == b);
    front::give_back(&[a.0 as isize, b.0 as isize]);
    pump(500);
    let s = state();
    assert!(s.0 == before.0 && s.2 == 2, "the game is in front and holds the mouse again: {s:?}");
    front::give_back(&[a.0 as isize]);
    let _ = game.kill();
    println!("ok");
}
#[cfg(not(windows))]
fn main() {}
