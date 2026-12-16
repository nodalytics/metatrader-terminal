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

/// The terminal's executable, as it appears in the process list.
const IMAGE: &str = "terminal64.exe";

/// A terminal that is running right now.
#[derive(Debug, Clone, PartialEq, Eq)]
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
