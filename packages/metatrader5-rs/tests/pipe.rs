#![cfg(windows)]

use metatrader5::pipe::{find_terminal_pipes, PipeTransport};
use std::io::Write as _;
use std::time::{Duration, Instant};

#[test]
fn discovery_returns_only_terminal_pipes() {
    for name in find_terminal_pipes().unwrap() {
        assert!(
            name.starts_with(r"\\.\pipe\MT5.Terminal."),
            "unexpected name: {name}"
        );
    }
}

#[test]
fn connecting_to_a_missing_pipe_fails_fast() {
    let start = Instant::now();
    let got = PipeTransport::connect(r"\\.\pipe\MT5.Terminal.0", Duration::from_millis(500));
    assert!(got.is_err());
    assert!(
        start.elapsed() < Duration::from_secs(3),
        "took {:?}",
        start.elapsed()
    );
}

/// A pipe server that accepts a connection and then says nothing — the
/// measured "terminal up, no broker session" state. Before the overlapped
/// read timeout existed, a client here blocked forever.
#[test]
fn a_silent_server_times_out_rather_than_hanging() {
    use std::ffi::OsStr;
    use std::io::Write;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT,
    };

    // A well-formed name so discovery's validation is not what rejects it.
    let name = format!(r"\\.\pipe\MT5.Terminal.{}", "a".repeat(64));
    let wide: Vec<u16> = OsStr::new(&name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let server = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_WAIT,
            1,
            4096,
            4096,
            0,
            std::ptr::null(),
        )
    };
    assert_ne!(server as isize, -1, "could not create the test pipe server");

    let handle = server as isize;
    std::thread::spawn(move || {
        // Accept, then deliberately never write a reply.
        unsafe { ConnectNamedPipe(handle as _, std::ptr::null_mut()) };
        std::thread::sleep(Duration::from_secs(30));
    });

    let start = Instant::now();
    let mut t = PipeTransport::connect(&name, Duration::from_millis(600))
        .expect("the server accepts, so connect must succeed");
    t.write_all(b"\x04\x00\x00\x00\x04\x00\x00\x00").ok();
    let mut buf = [0u8; 4];
    let got = std::io::Read::read(&mut t, &mut buf);
    let waited = start.elapsed();

    assert!(got.is_err(), "a silent server must not read successfully");
    assert_eq!(got.unwrap_err().kind(), std::io::ErrorKind::TimedOut);
    assert!(
        waited < Duration::from_secs(5),
        "took {waited:?}, should time out near 600ms"
    );
}
