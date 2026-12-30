//! Arranging the overlays without leaving the game. While the game is in front it holds the mouse. The
//! player's hotkey puts one of our windows in front, the way Alt+Tab would: the game lets go of the mouse
//! and keyboard by itself. Locking the overlays puts the game back in front. No key or click is ever
//! sent, and the game's window isn't changed.

#[cfg(windows)]
mod imp {
    use std::sync::Mutex;
    use std::time::Duration;

    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::PtInRect,
        UI::{
            Input::KeyboardAndMouse::{SendInput, INPUT, INPUT_MOUSE},
            WindowsAndMessaging::{ClipCursor, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindow, SetCursorPos, SetForegroundWindow, SwitchToThisWindow},
        },
    };

    /// The window that was in front before, usually the game.
    static BEFORE: Mutex<Option<isize>> = Mutex::new(None);

    fn hwnd(h: isize) -> HWND {
        HWND(h as *mut _)
    }

    fn ours(h: HWND) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid == std::process::id()
    }

    fn in_front(window: isize) -> bool {
        // Windows can say yes and still leave the other window in front, so look.
        for _ in 0..6 {
            if unsafe { GetForegroundWindow() } == hwnd(window) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    fn bring(window: isize) -> bool {
        unsafe {
            let _ = SetForegroundWindow(hwnd(window));
            if in_front(window) {
                return true;
            }
            // Windows only lets the program that got the last input do this, and when the key reached us
            // through the key watcher that is the game. An empty mouse event (no movement, no button)
            // makes it us.
            SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd(window));
            if in_front(window) {
                return true;
            }
            // What Alt+Tab itself does.
            SwitchToThisWindow(hwnd(window), true);
        }
        in_front(window)
    }

    pub fn take(window: isize) -> bool {
        let front = unsafe { GetForegroundWindow() };
        if front == hwnd(window) {
            return true;
        }
        if !bring(window) {
            return false;
        }
        let mut before = BEFORE.lock().unwrap();
        if before.is_none() && !front.is_invalid() {
            *before = Some(front.0 as isize);
        }
        drop(before);
        // A game that is slow to notice may hold the pointer a little longer, or have left it elsewhere.
        std::thread::spawn(move || {
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(100));
                let (mut at, mut r) = (POINT::default(), RECT::default());
                unsafe {
                    if !ours(GetForegroundWindow()) {
                        return;
                    }
                    let _ = ClipCursor(None);
                    if GetWindowRect(hwnd(window), &mut r).is_ok() && GetCursorPos(&mut at).is_ok() && !PtInRect(&r, at).as_bool() {
                        let _ = SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                    }
                }
            }
        });
        true
    }

    pub fn give_back(windows: &[isize]) {
        let Some(before) = BEFORE.lock().unwrap().take() else { return };
        unsafe {
            // Only when one of them still is in front: the player may have gone somewhere else meanwhile.
            if windows.contains(&(GetForegroundWindow().0 as isize)) && IsWindow(Some(hwnd(before))).as_bool() {
                let _ = SetForegroundWindow(hwnd(before));
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn take(_window: isize) -> bool {
        false
    }
    pub fn give_back(_windows: &[isize]) {}
}

/// Puts one of our windows in front, so the game frees the mouse. Best called right from the hotkey,
/// while Windows allows it most easily. False: the other window is still in front.
pub fn take(window: isize) -> bool {
    imp::take(window)
}

/// Puts the game back in front, if [`take`] had taken over and one of `windows` still is in front.
pub fn give_back(windows: &[isize]) {
    imp::give_back(windows)
}
