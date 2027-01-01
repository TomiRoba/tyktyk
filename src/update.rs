//! Self-update from GitHub Releases.
//!
//! Every release carries `latest.txt` with the version and the SHA-256 of `TykTyk-Setup.exe`,
//! which is the program itself: only the file name makes it open as the installer.
//! The new exe is checked, put next to the running one and swapped in by renaming.

use std::{ffi::c_void, fs, path::{Path, PathBuf}};
use windows::{core::*, Win32::{Networking::WinHttp::*, Security::Cryptography::*}};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const HOST: PCWSTR = w!("github.com");
const RELEASES: &str = "/TomiRoba/tyktyk/releases";
const MAX_EXE: usize = 32 << 20;

pub enum Outcome {
    UpToDate,
    /// The new exe is in place; the next start runs it.
    Installed(String),
    Failed,
}

pub fn check() -> Outcome {
    try_update().unwrap_or(Outcome::Failed)
}

fn try_update() -> Option<Outcome> {
    let manifest = String::from_utf8(get(&format!("{RELEASES}/latest/download/latest.txt"), 4096)?).ok()?;
    let (version, hash) = parse(&manifest)?;
    if !newer(&version, VERSION) {
        return Some(Outcome::UpToDate);
    }
    let exe = get(&format!("{RELEASES}/download/v{version}/TykTyk-Setup.exe"), MAX_EXE)?;
    if !exe.starts_with(b"MZ") || sha256(&exe)? != hash {
        return None;
    }
    install(&std::env::current_exe().ok()?, &exe).ok()?;
    Some(Outcome::Installed(version))
}

fn parse(manifest: &str) -> Option<(String, String)> {
    let field = |k: &str| manifest.lines().find_map(|l| l.trim().strip_prefix(k)?.strip_prefix('=')).map(str::to_owned);
    let (version, hash) = (field("version")?, field("sha256")?.to_lowercase());
    triple(&version)?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some((version, hash))
}

fn triple(v: &str) -> Option<[u32; 3]> {
    let mut it = v.split('.').map(|p| p.parse().ok());
    let t = [it.next()??, it.next()??, it.next()??];
    it.next().is_none().then_some(t)
}

fn newer(a: &str, b: &str) -> bool {
    triple(a) > triple(b)
}

fn sibling(exe: &Path, ext: &str) -> PathBuf {
    exe.with_extension(ext)
}

/// Windows lets a running exe be renamed, just not overwritten.
fn install(exe: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (new, old) = (sibling(exe, "new"), sibling(exe, "old"));
    fs::write(&new, bytes)?;
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old)?;
    fs::rename(&new, exe).inspect_err(|_| {
        let _ = fs::rename(&old, exe);
    })
}

/// Removes what the previous update left behind.
pub fn clean() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(sibling(&exe, "old"));
        let _ = fs::remove_file(sibling(&exe, "new"));
    }
}

fn sha256(data: &[u8]) -> Option<String> {
    let mut out = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.ok().ok()?;
    Some(out.iter().map(|b| format!("{b:02x}")).collect())
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

/// HTTPS GET through the system stack; follows GitHub's redirects to its file host.
fn get(path: &str, limit: usize) -> Option<Vec<u8>> {
    let some = |p: *mut c_void| (!p.is_null()).then_some(Handle(p));
    unsafe {
        let session = some(WinHttpOpen(w!("TykTyk-updater"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        let server = some(WinHttpConnect(session.0, HOST, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = some(WinHttpOpenRequest(server.0, w!("GET"), &HSTRING::from(path), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None,
            Some(&mut status as *mut _ as _), &mut size, std::ptr::null_mut()).ok()?;
        if status != 200 {
            return None;
        }
        let mut body = vec![];
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut n = 0;
            WinHttpReadData(request.0, chunk.as_mut_ptr() as _, chunk.len() as u32, &mut n).ok()?;
            if n == 0 {
                return Some(body);
            }
            body.extend_from_slice(&chunk[..n as usize]);
            if body.len() > limit {
                return None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_and_manifest() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(!newer("1.0.0", "1.0.0"));
        let hash = "ab".repeat(32);
        assert!(parse(&format!("version=1.2.3\r\nsha256={hash}\r\n")).is_some());
        assert!(parse(&format!("version=../evil\nsha256={hash}")).is_none());
        assert!(parse("version=1.2.3\nsha256=zz").is_none());
    }

    #[test]
    fn hash_matches_known_vector() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn install_swaps_files() {
        let dir = std::env::temp_dir().join(format!("tyktyk-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tyktyk.exe");
        fs::write(&exe, b"one").unwrap();
        install(&exe, b"two").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"two");
        assert_eq!(fs::read(dir.join("tyktyk.old")).unwrap(), b"one");
        fs::remove_dir_all(dir).unwrap();
    }
}
