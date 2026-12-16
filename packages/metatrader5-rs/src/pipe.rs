//! The Windows named-pipe transport.
//!
//! The terminal publishes one pipe per data directory, named
//! `MT5.Terminal.<64 hex>`, where the digest is a function of that directory's
//! path. The name is not predictable from outside, so it is discovered by
//! listing the pipe namespace — which works on Windows and fails outright
//! inside a Wine prefix, where a name must be supplied instead.

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
    OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

use crate::codec::is_terminal_pipe_name;

const PIPE_DIR: &str = r"\\.\pipe\";

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Every terminal pipe currently published, as full `\\.\pipe\MT5.Terminal.*`
/// names.
///
/// Fails rather than returning an empty list where the pipe namespace cannot
/// be listed, which is what a Wine prefix does: a healthy terminal there is
/// indistinguishable from none if the error is swallowed.
pub fn find_terminal_pipes() -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(PIPE_DIR)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if is_terminal_pipe_name(&name) {
            found.push(format!("{PIPE_DIR}{name}"));
        }
    }
    found.sort();
    Ok(found)
}

/// An open connection to one terminal pipe.
///
/// Every read and write is bounded by the timeout given at connect time. That
/// is the whole point of the overlapped handle: a terminal with no broker
/// session accepts a connection and then never answers, and a synchronous
/// handle would block there forever, stalling the one worker that owns the
/// terminal.
pub struct PipeTransport {
    handle: HANDLE,
    event: HANDLE,
    timeout: Duration,
}

// SAFETY: a Windows HANDLE is process-wide, not thread-affine. Every method
// here takes &mut self, so only one thread can use the handle at a time, which
// is what the pipe requires. The bridge above runs this on a worker thread.
unsafe impl Send for PipeTransport {}

impl PipeTransport {
    /// The process id of whatever is serving this pipe.
    ///
    /// A pipe name derived from a path is predictable by anyone who knows the
    /// rule, so a local process can create that name first and collect
    /// whatever a client sends. Checking the server's identity is what makes
    /// sending credentials safe.
    pub fn server_process_id(&self) -> io::Result<u32> {
        let mut pid: u32 = 0;
        // SAFETY: self.handle is a live pipe handle; pid is a valid out-param.
        let ok = unsafe { GetNamedPipeServerProcessId(self.handle, &mut pid) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(pid)
    }

    /// Wait for the pipe to be available, then open it.
    ///
    /// `WaitNamedPipeW` only waits for an instance to accept a connection; it
    /// says nothing about whether the server will ever reply. The read
    /// timeout, not this wait, is what covers a silent server.
    pub fn connect(name: &str, timeout: Duration) -> io::Result<Self> {
        let wide_name = wide(name);
        // u32::MAX is NMPWAIT_WAIT_FOREVER and 0 is NMPWAIT_USE_DEFAULT_WAIT,
        // so neither sentinel may be reached by clamping a real duration.
        let ms = timeout.as_millis().clamp(1, u32::MAX as u128 - 1) as u32;
        // SAFETY: wide_name is NUL-terminated and outlives the call.
        if unsafe { WaitNamedPipeW(wide_name.as_ptr(), ms) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: as above; the handle is checked before any use.
        let handle = unsafe {
            CreateFileW(
                wide_name.as_ptr(),
                FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                // Cap what a pipe server may do with our identity: we do not
                // own this pipe, and anything local could publish the name.
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a manual-reset, initially-unsignalled, unnamed event.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            let err = io::Error::last_os_error();
            // SAFETY: handle came from CreateFileW above and is not used again.
            unsafe { CloseHandle(handle) };
            return Err(err);
        }
        Ok(Self {
            handle,
            event,
            timeout,
        })
    }

    /// Drive one overlapped operation to completion, or give up on timeout.
    fn finish(&self, started: i32, ov: &mut OVERLAPPED) -> io::Result<usize> {
        if started == 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                return Err(err);
            }
            let ms = self.timeout.as_millis().min(u32::MAX as u128 - 1) as u32;
            // SAFETY: the event is ours and outlives the wait.
            if unsafe { WaitForSingleObject(self.event, ms) } != WAIT_OBJECT_0 {
                // SAFETY: cancels only operations this handle issued; the
                // OVERLAPPED stays alive until GetOverlappedResult returns.
                unsafe { CancelIoEx(self.handle, ov) };
                let mut ignored = 0u32;
                unsafe { GetOverlappedResult(self.handle, ov, &mut ignored, 1) };
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the terminal accepted the connection but did not answer in time",
                ));
            }
        }
        let mut moved = 0u32;
        // SAFETY: ov belongs to the operation just awaited.
        if unsafe { GetOverlappedResult(self.handle, ov, &mut moved, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(moved as usize)
    }

    fn overlapped(&self) -> OVERLAPPED {
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = self.event;
        ov
    }
}

impl Read for PipeTransport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        let mut ov = self.overlapped();
        // SAFETY: buf is valid for len bytes; ov lives until finish returns.
        let started = unsafe {
            ReadFile(
                self.handle,
                buf.as_mut_ptr(),
                len,
                std::ptr::null_mut(),
                &mut ov,
            )
        };
        self.finish(started, &mut ov)
    }
}

impl Write for PipeTransport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let len = buf.len().min(u32::MAX as usize) as u32;
        let mut ov = self.overlapped();
        // SAFETY: buf is valid for len bytes; ov lives until finish returns.
        let started = unsafe {
            WriteFile(
                self.handle,
                buf.as_ptr(),
                len,
                std::ptr::null_mut(),
                &mut ov,
            )
        };
        self.finish(started, &mut ov)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for PipeTransport {
    fn drop(&mut self) {
        // SAFETY: both handles came from this module and are closed once;
        // the struct is neither Clone nor Copy and the fields are private.
        unsafe {
            if !self.event.is_null() {
                CloseHandle(self.event);
            }
            if self.handle != INVALID_HANDLE_VALUE {
                CloseHandle(self.handle);
            }
        }
    }
}
