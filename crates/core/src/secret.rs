//! "Remember the passphrase on this PC". The SDK says never to store the passphrase in clear
//! text, so it is saved only encrypted for the player's own account: with DPAPI on Windows, with
//! systemd's credentials service on Linux. Only the same user on the same PC can read it back.
//! Where neither exists it stays in memory only.
use std::path::Path;

/// Whether the passphrase can be remembered here.
pub fn available() -> bool {
    imp::available()
}

pub fn save(path: &Path, passphrase: &str) -> Result<(), String> {
    let blob = imp::protect(passphrase.as_bytes())?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, blob).map_err(|e| format!("Couldn't save the passphrase: {e}"))
}

pub fn load(path: &Path) -> Option<String> {
    let blob = std::fs::read(path).ok()?;
    String::from_utf8(imp::unprotect(&blob).ok()?).ok()
}

pub fn forget(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(windows)]
mod imp {
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::{LocalFree, HLOCAL},
            Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
        },
    };

    pub fn available() -> bool {
        true
    }

    const ENTROPY: &[u8] = b"sc-telemetry-dashboard passphrase";

    fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: the API returned a buffer of cbData bytes that we must free with LocalFree.
        unsafe {
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(out.pbData as _)));
            v
        }
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: input and entropy point to live buffers for the duration of the call.
        unsafe { CryptProtectData(&input, PCWSTR::null(), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| format!("Windows couldn't encrypt the passphrase: {e}"))?;
        Ok(take(out))
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as above.
        unsafe { CryptUnprotectData(&input, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| e.to_string())?;
        Ok(take(out))
    }
}

/// systemd's credentials service (systemd 256 and newer) encrypts with a key that only root can
/// read, for this one user on this PC: the counterpart of DPAPI. It asks for nothing and needs no
/// password store. The passphrase goes through a pipe, never on a command line.
#[cfg(target_os = "linux")]
mod imp {
    use std::{
        io::{Read, Write},
        path::Path,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };

    /// Systems that encrypt for a single user have this socket.
    const SERVICE: &str = "/run/systemd/io.systemd.Credentials";
    const NAME: &str = "--name=sc-telemetry-dashboard-passphrase";
    const WAIT: Duration = Duration::from_secs(10);

    pub fn available() -> bool {
        Path::new(SERVICE).exists() && std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join("systemd-creds").is_file()))
    }

    fn run(args: &[&str], input: &[u8]) -> Result<Vec<u8>, String> {
        let mut cmd = Command::new("systemd-creds");
        cmd.args(args).args(["--user", NAME, "-", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        crate::system_libraries(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        // Both ways are a few hundred bytes, which fit in the pipes: neither side can block.
        if let Some(mut i) = child.stdin.take() {
            let _ = i.write_all(input);
        }
        let end = Instant::now() + WAIT;
        let ok = loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => break status.success(),
                None if Instant::now() > end => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("systemd-creds didn't answer".into());
                }
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        let mut out = Vec::new();
        if let Some(mut o) = child.stdout.take() {
            o.read_to_end(&mut out).map_err(|e| e.to_string())?;
        }
        if ok && !out.is_empty() { Ok(out) } else { Err("systemd-creds refused".into()) }
    }

    pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
        if !available() {
            return Err("this system can't store the passphrase encrypted (that needs systemd 256 or newer).".into());
        }
        // The PC's own key only: tied to the TPM as well, a firmware update could lose it.
        run(&["encrypt", "--with-key=host"], data).or_else(|_| run(&["encrypt"], data)).map_err(|e| format!("the passphrase couldn't be encrypted, so it isn't saved: {e}"))
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
        run(&["decrypt"], data)
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    pub fn available() -> bool {
        false
    }
    pub fn protect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("this system can't store the passphrase encrypted.".into())
    }
    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>, String> {
        Err("not supported".into())
    }
}
