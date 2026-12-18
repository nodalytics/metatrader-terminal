//! Finding running terminals by looking at processes, not pipes.
//!
//! The pipe namespace cannot be listed inside a Wine prefix, but the process
//! list can — which is how the Python package finds a terminal there too. Each
//! terminal names its pipe after a digest of its own executable path, so
//! several terminals in different directories resolve to different pipes with
//! no ambiguity.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, MAX_PATH};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::naming::pipe_name_for_terminal;

use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// The terminal's executable, as it appears in the process list.
const IMAGE: &str = "terminal64.exe";

/// A terminal that is running right now.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Terminal {
    pub pid: u32,
    /// Full path to `terminal64.exe`, as the process reports it.
    pub exe_path: String,
    /// The pipe this terminal publishes, derived from `exe_path`.
    pub pipe_name: String,
}

fn wide_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end])
        .to_string_lossy()
        .into_owned()
}

/// The full image path of a process, or `None` where it cannot be read.
///
/// A terminal running as another user is the ordinary reason this fails, and
/// it is not an error for our purposes: that terminal is not ours to drive.
pub(crate) fn image_path(pid: u32) -> Option<String> {
    // SAFETY: a failed open returns null, which is checked before use.
    let h: HANDLE = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let mut buf = [0u16; MAX_PATH as usize * 4];
    let mut len = buf.len() as u32;
    // SAFETY: buf is valid for len units; len is updated to what was written.
    let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) };
    // SAFETY: h came from OpenProcess above and is not used again.
    unsafe { CloseHandle(h) };
    if ok == 0 {
        return None;
    }
    Some(wide_to_string(&buf[..len as usize]))
}

/// Every running terminal, with the pipe each one publishes.
///
/// Works where pipe enumeration does not, which is the point.
pub fn find_running_terminals() -> io::Result<Vec<Terminal>> {
    // SAFETY: checked against INVALID_HANDLE_VALUE before use.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    let mut found = Vec::new();
    // SAFETY: entry.dwSize is set as the API requires; snap is valid here.
    let mut ok = unsafe { Process32FirstW(snap, &mut entry) };
    while ok != 0 {
        let name = wide_to_string(&entry.szExeFile);
        if name.eq_ignore_ascii_case(IMAGE) {
            if let Some(exe_path) = image_path(entry.th32ProcessID) {
                found.push(Terminal {
                    pid: entry.th32ProcessID,
                    pipe_name: pipe_name_for_terminal(&exe_path),
                    exe_path,
                });
            }
        }
        // SAFETY: as above.
        ok = unsafe { Process32NextW(snap, &mut entry) };
    }
    // SAFETY: snap came from CreateToolhelp32Snapshot and is closed once.
    unsafe { CloseHandle(snap) };

    found.sort_by(|a, b| a.exe_path.cmp(&b.exe_path));
    Ok(found)
}

/// The SID of the user a process runs as, as raw token bytes.
///
/// `None` where the token cannot be read, which includes a process running at
/// a higher integrity level. A caller treats that as a refusal, never as a
/// pass: failing open here would defeat the whole check.
fn token_user(process: HANDLE) -> Option<Vec<u8>> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `process` is a live handle; token is a valid out-param.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut needed: u32 = 0;
    // SAFETY: a null buffer with zero length is the documented way to ask for
    // the required size; it sets `needed` and fails.
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        // SAFETY: token came from OpenProcessToken above.
        unsafe { CloseHandle(token) };
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    // SAFETY: buf is valid for `needed` bytes, which is what the call asked for.
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    // SAFETY: token is live and closed exactly once.
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return None;
    }
    Some(buf)
}

/// Whether `pid` runs as the same user as this process.
///
/// Comparing a server's image path proves only that it runs that binary. Two
/// users on one machine can each run the same installation, and because the
/// pipe name is a digest of the path, both publish the *same* name — so a
/// path match alone would happily send credentials into another user's
/// terminal session.
pub(crate) fn runs_as_same_user(pid: u32) -> bool {
    // SAFETY: a failed open returns null, checked before use.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return false;
    }
    let theirs = token_user(h);
    // SAFETY: h came from OpenProcess and is closed once.
    unsafe { CloseHandle(h) };
    // SAFETY: a pseudo-handle to our own process needs no close.
    let ours = token_user(unsafe { GetCurrentProcess() });
    match (theirs, ours) {
        (Some(a), Some(b)) => {
            // A short buffer would be the kernel reporting a size that does
            // not cover the struct. Nothing observed does that, but reading
            // past the end on the credential path is not a risk worth taking.
            let need = std::mem::size_of::<TOKEN_USER>();
            if a.len() < need || b.len() < need {
                return false;
            }
            // read_unaligned, not a dereference: these are Vec<u8>, aligned to
            // 1, and TOKEN_USER holds a pointer so it wants 8. Casting an
            // under-aligned pointer and dereferencing it is undefined even
            // where the hardware tolerates it, and an optimiser is entitled to
            // act on that.
            // SAFETY: each buffer is at least size_of::<TOKEN_USER>() long, as
            // just checked, and read_unaligned imposes no alignment.
            let tu_a = unsafe { std::ptr::read_unaligned(a.as_ptr().cast::<TOKEN_USER>()) };
            // SAFETY: as above, for b.
            let tu_b = unsafe { std::ptr::read_unaligned(b.as_ptr().cast::<TOKEN_USER>()) };
            // SAFETY: both SIDs point into buffers still owned by a and b,
            // which outlive this call.
            unsafe { EqualSid(tu_a.User.Sid, tu_b.User.Sid) != 0 }
        }
        _ => false,
    }
}
