//! The Windows named-pipe transport.
//!
//! The terminal publishes one pipe per data directory, named
//! `MT5.Terminal.<64 hex>`, where the digest is a function of that directory's
//! path. The name is therefore not predictable from outside, so it is
//! discovered by listing the pipe namespace rather than computed.

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_GENERIC_READ, FILE_GENERIC_WRITE, OPEN_EXISTING,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Pipes::WaitNamedPipeW;

const PIPE_DIR: &str = r"\\.\pipe\";
const TERMINAL_PREFIX: &str = "MT5.Terminal.";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/// Every terminal pipe currently published, as full `\\.\pipe\MT5.Terminal.*`
/// names.
///
/// Enumeration works on Windows and returns nothing under Wine, where the name
/// must be supplied instead.
pub fn find_terminal_pipes() -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(PIPE_DIR)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if name.starts_with(TERMINAL_PREFIX) {
            found.push(format!("{PIPE_DIR}{name}"));
        }
    }
    found.sort();
    Ok(found)
}

/// An open connection to one terminal pipe.
pub struct PipeTransport {
    handle: HANDLE,
}

impl PipeTransport {
    /// Wait for the pipe to be available, then open it.
    ///
    /// The wait matters: a terminal with no broker session publishes its pipe
    /// but does not answer on it, and without a bounded wait a client hangs
    /// there instead of failing.
    pub fn connect(name: &str, timeout: Duration) -> io::Result<Self> {
        let wide_name = wide(name);
        let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        // SAFETY: wide_name is NUL-terminated and outlives the call.
        if unsafe { WaitNamedPipeW(wide_name.as_ptr(), ms) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: as above; the returned handle is checked before use.
        let handle = unsafe {
            CreateFileW(
                wide_name.as_ptr(),
                FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                // Cap what a pipe server may do with our identity. Without
                // this a server on the other end can impersonate the
                // connecting client, and we do not own this pipe - anything
                // local could have published the name before the terminal did.
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle })
    }
}

impl Read for PipeTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut read = 0u32;
        // SAFETY: buf is valid for its own length; read receives the count.
        let ok = unsafe {
            ReadFile(
                self.handle,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(read as usize)
    }
}

impl Write for PipeTransport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut written = 0u32;
        // SAFETY: buf is valid for its own length; written receives the count.
        let ok = unsafe {
            WriteFile(
                self.handle,
                buf.as_ptr(),
                buf.len() as u32,
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(written as usize)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for PipeTransport {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE {
            // SAFETY: the handle came from CreateFileW and is closed once.
            unsafe { CloseHandle(self.handle) };
        }
    }
}
