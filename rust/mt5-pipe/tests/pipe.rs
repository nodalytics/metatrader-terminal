#![cfg(windows)]

use mt5_pipe::pipe::{find_terminal_pipes, PipeTransport};
use std::time::{Duration, Instant};

#[test]
fn discovery_returns_only_terminal_pipes() {
    for name in find_terminal_pipes().unwrap() {
        assert!(name.starts_with(r"\\.\pipe\MT5.Terminal."), "unexpected name: {name}");
    }
}

#[test]
fn connecting_to_a_missing_pipe_fails_fast() {
    let start = Instant::now();
    let got = PipeTransport::connect(r"\\.\pipe\MT5.Terminal.0", Duration::from_millis(500));
    assert!(got.is_err());
    assert!(start.elapsed() < Duration::from_secs(3), "took {:?}", start.elapsed());
}
