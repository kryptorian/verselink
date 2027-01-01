//! One copy of the desktop app at a time. Two would both speak, both answer push-to-talk and
//! overwrite each other's saved files. A second start asks the player what to do: show the copy
//! that is open, or close it and start this one.
//!
//! The copy that runs holds a lock on a file in the data folder; the system lets go of it when the
//! program ends, also after a crash. Versions up to 0.4.189 hold no lock, so on Windows running
//! copies are also found by their program name.
use std::{
    fs::File,
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

const LOCK: &str = "running.lock";
const INFO: &str = "running.json";
/// Where the app normally answers (see `Options::port`).
const PORT: u16 = 8642;

/// Held for as long as this copy runs.
static HELD: Mutex<Option<File>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    /// Bring the running copy to the front and end this one.
    Show,
    /// Quit the running copy and start this one.
    #[cfg_attr(not(windows), allow(dead_code))]
    Replace,
    /// The question was closed: this copy ends, the other stays.
    Nothing,
}

/// A copy of the app that is already running.
#[derive(Debug, Clone, Default, PartialEq)]
struct Other {
    pids: Vec<u32>,
    /// Ports of the copies that answer. Empty: it is starting, ending or stuck.
    ports: Vec<u16>,
    version: Option<String>,
}

/// Makes this the only running copy. False: another one stays and this one must end.
pub fn only_copy(dir: &Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    // A copy that is just starting, or ending after an update, gets a moment.
    let Some(mut other) = wait_until_free(dir, Duration::from_secs(5), true) else { return true };
    let mut trouble = "";
    loop {
        match imp::ask(&other, trouble) {
            Choice::Show => {
                for pid in &other.pids {
                    imp::let_come_to_front(*pid);
                }
                if other.ports.iter().any(|p| post(*p, r#"{"show":true}"#)) {
                    return false;
                }
                trouble = "It doesn't answer, so its window can't be shown. You can close it and start this one.";
            }
            Choice::Replace => {
                if replace(dir, &other) {
                    return true;
                }
                trouble = "It couldn't be closed. End VerseLink in Task Manager, then try again.";
            }
            Choice::Nothing => return false,
        }
        other = match look(dir) {
            Some(o) => o,
            None => return true,
        };
    }
}

/// This copy's server is up: tells a later start where to reach it.
pub fn serving(dir: &Path, port: u16) {
    if HELD.lock().unwrap().is_some() {
        let _ = std::fs::write(dir.join(INFO), json!({ "pid": std::process::id(), "port": port, "version": crate::update::CURRENT }).to_string());
    }
}

/// Where the running copy answers: the player may have picked another port than the usual one.
pub fn running_port(dir: &Path) -> u16 {
    let info: Value = std::fs::read(dir.join(INFO)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    info["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(PORT)
}

/// Just before this copy ends to restart into a new version.
pub fn release() {
    HELD.lock().unwrap().take();
}

/// Takes the lock. False only if another copy has it: a folder that can't be written to must not
/// keep the app from starting.
fn take_lock(dir: &Path) -> bool {
    let mut held = HELD.lock().unwrap();
    if held.is_some() {
        return true;
    }
    let Ok(f) = File::options().create(true).truncate(false).write(true).open(dir.join(LOCK)) else { return true };
    match f.try_lock() {
        Ok(()) => {
            // What the last copy wrote no longer holds.
            let _ = std::fs::remove_file(dir.join(INFO));
            *held = Some(f);
            true
        }
        Err(std::fs::TryLockError::WouldBlock) => false,
        Err(std::fs::TryLockError::Error(_)) => true,
    }
}

/// The other copy, or None when this is the only one (which then holds the lock).
fn look(dir: &Path) -> Option<Other> {
    let mut pids = imp::copies();
    let mut try_ports = Vec::new();
    let mut version = None;
    if !take_lock(dir) {
        let info: Value = std::fs::read(dir.join(INFO)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if let Some(pid) = info["pid"].as_u64().map(|p| p as u32).filter(|p| !pids.contains(p)) {
            pids.push(pid);
        }
        try_ports.extend(info["port"].as_u64().and_then(|p| u16::try_from(p).ok()));
        version = info["version"].as_str().map(str::to_owned);
    } else if pids.is_empty() {
        return None;
    }
    try_ports.push(PORT);
    try_ports.extend(pids.iter().flat_map(|p| imp::ports(*p)));
    let mut ports: Vec<u16> = Vec::new();
    for p in try_ports {
        if !ports.contains(&p) && is_app(p) {
            ports.push(p);
        }
    }
    if let (None, Some(p)) = (&version, ports.first()) {
        version = request(*p, "GET", "/api/update", "").and_then(|b| serde_json::from_str::<Value>(&b).ok()).and_then(|v| v["current"].as_str().map(str::to_owned));
    }
    Some(Other { pids, ports, version })
}

/// Waits for the other copy to go. Some: it is still there. With `or_answers` it doesn't wait for
/// one that answers, because that one is running normally.
fn wait_until_free(dir: &Path, most: Duration, or_answers: bool) -> Option<Other> {
    let start = Instant::now();
    loop {
        let other = look(dir)?;
        if (or_answers && !other.ports.is_empty()) || start.elapsed() >= most {
            return Some(other);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Quits every other copy the normal way, so each saves its recap. One that is stuck, or that still
/// shows this same question, is ended.
fn replace(dir: &Path, other: &Other) -> bool {
    for p in &other.ports {
        post(*p, r#"{"quit":true}"#);
    }
    // A copy stops answering when it has saved everything; then it is gone in a moment.
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) && other.ports.iter().any(|p| is_app(*p)) {
        std::thread::sleep(Duration::from_millis(200));
    }
    if wait_until_free(dir, Duration::from_secs(3), false).is_none() {
        return true;
    }
    for pid in imp::copies() {
        imp::end(pid);
    }
    wait_until_free(dir, Duration::from_secs(3), false).is_none()
}

/// True if the desktop app answers there (not the command-line version, or another program).
fn is_app(port: u16) -> bool {
    request(port, "GET", "/api/window", "").and_then(|b| serde_json::from_str::<Value>(&b).ok()).is_some_and(|v| v["desktop"] == true)
}

fn post(port: u16, body: &str) -> bool {
    request(port, "POST", "/api/window", body).is_some()
}

/// One request to the app on this PC. None if it isn't running or refused.
pub fn request(port: u16, method: &str, path: &str, body: &str) -> Option<String> {
    let host = format!("127.0.0.1:{port}");
    let mut s = TcpStream::connect_timeout(&host.parse().ok()?, Duration::from_millis(500)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(s, "{method} {path} HTTP/1.0\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).ok()?;
    let mut answer = String::new();
    s.read_to_string(&mut answer).ok()?;
    let (head, body) = answer.split_once("\r\n\r\n")?;
    head.split(' ').nth(1).filter(|code| *code == "200")?;
    Some(body.to_owned())
}

/// What the question says under its title.
#[cfg_attr(not(windows), allow(dead_code))]
fn explain(other: &Other, trouble: &str) -> String {
    let mine = crate::update::CURRENT;
    let mut s = match (&other.version, other.ports.len()) {
        (_, n) if n > 1 => format!("{n} copies of VerseLink are open. This one is version {mine}."),
        (Some(v), _) if v == mine => format!("Version {v} is open already, the same as this one."),
        (Some(v), _) => format!("Version {v} is open already. This one is version {mine}."),
        (None, _) => format!("A copy is open already. This one is version {mine}."),
    };
    s.push_str(" If you don't see its window, it is in the tray by the clock.");
    if !trouble.is_empty() {
        s = format!("{trouble}\n\n{s}");
    }
    s
}

#[cfg(windows)]
mod imp {
    use super::{Choice, Other};
    use windows::{
        core::{s, w, HRESULT, PCWSTR, PWSTR},
        Win32::{
            Foundation::{CloseHandle, HWND, LPARAM, WPARAM},
            NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER},
            System::{
                LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
                Threading::{OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE},
            },
            UI::{
                Controls::{TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TASKDIALOG_BUTTON, TASKDIALOG_NOTIFICATIONS, TDCBF_CANCEL_BUTTON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_USE_COMMAND_LINKS, TDN_CREATED},
                HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
                WindowsAndMessaging::{AllowSetForegroundWindow, MessageBoxW, SetForegroundWindow, SetWindowPos, HWND_TOPMOST, IDNO, IDYES, MB_ICONINFORMATION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNOCANCEL, SWP_NOMOVE, SWP_NOSIZE},
            },
        },
    };

    const NAME: &str = "VerseLink.exe";

    /// Other running copies of this user, whatever folder they are in.
    pub fn copies() -> Vec<u32> {
        let own = std::env::current_exe().ok();
        let own_name = own.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        crate::boost::own_session_processes()
            .into_iter()
            .filter(|(pid, name)| *pid != std::process::id() && (name.eq_ignore_ascii_case(NAME) || name.eq_ignore_ascii_case(&own_name)))
            // Another program could have the same name: ours has scdash.exe next to it.
            .filter(|(pid, _)| image(*pid).is_some_and(|p| Some(&p) == own.as_ref() || p.with_file_name("scdash.exe").exists()))
            .map(|(pid, _)| pid)
            .collect()
    }

    fn image(pid: u32) -> Option<std::path::PathBuf> {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
        }
        Some(String::from_utf16_lossy(&buf[..len as usize]).into())
    }

    /// Ports the program listens on: a second copy up to 0.4.189 took any free one.
    pub fn ports(pid: u32) -> Vec<u16> {
        const IPV4: u32 = 2;
        let mut size = 0u32;
        unsafe {
            GetExtendedTcpTable(None, &mut size, false, IPV4, TCP_TABLE_OWNER_PID_LISTENER, 0);
            // Room for a few more, in case some open meanwhile. u32 units keep the rows aligned.
            let mut buf = vec![0u32; size as usize / 4 + 64];
            size = (buf.len() * 4) as u32;
            if GetExtendedTcpTable(Some(buf.as_mut_ptr().cast()), &mut size, false, IPV4, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
                return Vec::new();
            }
            let rows = (buf[0] as usize).min((buf.len() - 1) * 4 / std::mem::size_of::<MIB_TCPROW_OWNER_PID>());
            let rows = std::slice::from_raw_parts(buf.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(), rows);
            rows.iter().filter(|r| r.dwOwningPid == pid).map(|r| u16::from_be(r.dwLocalPort as u16)).collect()
        }
    }

    /// Windows lets a program come to the front only if the one in front allows it.
    pub fn let_come_to_front(pid: u32) {
        unsafe {
            let _ = AllowSetForegroundWindow(pid);
        }
    }

    pub fn end(pid: u32) {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
            }
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    pub fn ask(other: &Other, trouble: &str) -> Choice {
        let several = other.ports.len() > 1;
        let title = "VerseLink is already running";
        let text = super::explain(other, trouble);
        let show = "Show the one that's running";
        let replace = if several { "Close them and start this one" } else { "Close it and start this one" };
        task_dialog(title, &text, show, replace).unwrap_or_else(|| {
            let text = wide(&format!("{title}.\n\n{text}\n\nYes: {show}\nNo: {replace}"));
            match unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("VerseLink"), MB_YESNOCANCEL | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST) } {
                IDYES => Choice::Show,
                IDNO => Choice::Replace,
                _ => Choice::Nothing,
            }
        })
    }

    /// In front of the running copy, also when that is set to stay on top.
    unsafe extern "system" fn on_dialog(window: HWND, what: TASKDIALOG_NOTIFICATIONS, _: WPARAM, _: LPARAM, _: isize) -> HRESULT {
        if what == TDN_CREATED {
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
            let _ = SetForegroundWindow(window);
        }
        HRESULT(0)
    }

    /// The question with its answers written on the buttons. Looked up at run time: linked in, a
    /// Windows without it wouldn't start the app at all.
    fn task_dialog(title: &str, text: &str, show: &str, replace: &str) -> Option<Choice> {
        type TaskDialogIndirect = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut i32) -> HRESULT;
        const SHOW: i32 = 101;
        const REPLACE: i32 = 102;
        let (title, text, show, replace) = (wide(title), wide(text), wide(show), wide(replace));
        let buttons = [
            TASKDIALOG_BUTTON { nButtonID: SHOW, pszButtonText: PCWSTR(show.as_ptr()) },
            TASKDIALOG_BUTTON { nButtonID: REPLACE, pszButtonText: PCWSTR(replace.as_ptr()) },
        ];
        unsafe {
            let f = GetProcAddress(LoadLibraryW(w!("comctl32.dll")).ok()?, s!("TaskDialogIndirect"))?;
            let f: TaskDialogIndirect = std::mem::transmute(f);
            let mut c: TASKDIALOGCONFIG = std::mem::zeroed();
            c.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
            c.hInstance = GetModuleHandleW(None).ok()?.into();
            c.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_USE_COMMAND_LINKS;
            c.dwCommonButtons = TDCBF_CANCEL_BUTTON;
            c.pszWindowTitle = w!("VerseLink");
            // 65533: the standard information icon (TD_INFORMATION_ICON).
            c.Anonymous1 = TASKDIALOGCONFIG_0 { pszMainIcon: PCWSTR(65533usize as *const u16) };
            c.pszMainInstruction = PCWSTR(title.as_ptr());
            c.pszContent = PCWSTR(text.as_ptr());
            c.cButtons = buttons.len() as u32;
            c.pButtons = buttons.as_ptr();
            c.nDefaultButton = SHOW;
            c.pfCallback = Some(on_dialog);
            let mut picked = 0;
            // Sharp letters on scaled screens. Only for this question: the window sets its own later.
            let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let r = f(&c, &mut picked, std::ptr::null_mut(), std::ptr::null_mut());
            SetThreadDpiAwarenessContext(before);
            r.ok().ok()?;
            Some(match picked {
                SHOW => Choice::Show,
                REPLACE => Choice::Replace,
                _ => Choice::Nothing,
            })
        }
    }
}

/// Linux: a plain second start already shows the running copy (linux_commands.rs in the desktop app).
#[cfg(not(windows))]
mod imp {
    use super::{Choice, Other};

    pub fn copies() -> Vec<u32> {
        Vec::new()
    }
    pub fn ports(_pid: u32) -> Vec<u16> {
        Vec::new()
    }
    pub fn let_come_to_front(_pid: u32) {}
    pub fn end(_pid: u32) {}
    pub fn ask(other: &Other, trouble: &str) -> Choice {
        if trouble.is_empty() && !other.ports.is_empty() {
            eprintln!("VerseLink is already running: showing its window. To end it: sc-telemetry-dashboard --quit");
            return Choice::Show;
        }
        let pid = other.pids.first().map(|p| format!(" (process {p})")).unwrap_or_default();
        eprintln!("VerseLink is already running{pid} but doesn't answer. End it, then start again.");
        Choice::Nothing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_which_versions() {
        let mine = crate::update::CURRENT;
        let one = |v: Option<&str>| Other { pids: vec![7], ports: vec![PORT], version: v.map(str::to_owned) };
        assert!(explain(&one(Some(mine)), "").contains("the same as this one"));
        let old = explain(&one(Some("0.4.180")), "");
        assert!(old.contains("0.4.180") && old.contains(mine) && old.contains("by the clock"));
        assert!(explain(&Other { ports: vec![PORT, 51000], ..one(None) }, "").starts_with("2 copies"));
        assert!(explain(&one(None), "Trouble.").starts_with("Trouble.\n\n"));
    }

    /// The lock is let go when asked, and a leftover file from a crash doesn't count as a copy.
    #[test]
    fn lock_is_taken_once() {
        let dir = std::env::temp_dir().join(format!("scdash-single-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LOCK), b"").unwrap();
        std::fs::write(dir.join(INFO), br#"{"pid":1,"port":1}"#).unwrap();
        // Another copy has it.
        let theirs = File::options().write(true).open(dir.join(LOCK)).unwrap();
        theirs.try_lock().unwrap();
        assert!(!take_lock(&dir));
        drop(theirs);
        assert!(take_lock(&dir));
        assert!(!dir.join(INFO).exists());
        serving(&dir, 1234);
        assert!(std::fs::read_to_string(dir.join(INFO)).unwrap().contains("1234"));
        let second = File::options().write(true).open(dir.join(LOCK)).unwrap();
        assert!(second.try_lock().is_err());
        release();
        second.try_lock().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
