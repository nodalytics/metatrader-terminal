mod common;
use common::unhex;
use metatrader5::client::{Client, ClientError};
use std::io::{self, Read, Write};

/// A transport that replays canned bytes, then fails, so a desynchronised
/// stream can be reproduced without a terminal.
struct Fake {
    reads: Vec<Vec<u8>>,
    fail_after: usize,
    served: usize,
}

impl Fake {
    fn new(reads: Vec<Vec<u8>>, fail_after: usize) -> Self {
        Self {
            reads,
            fail_after,
            served: 0,
        }
    }
}

impl Read for Fake {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.served >= self.fail_after {
            return Err(io::Error::other("link dropped mid-frame"));
        }
        let chunk = self.reads.remove(0);
        self.served += 1;
        buf[..chunk.len()].copy_from_slice(&chunk);
        Ok(chunk.len())
    }
}

impl Write for Fake {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_failed_read_poisons_the_connection() {
    // The length arrives, then the link dies: the body is still in the pipe,
    // so every later reply is offset by a frame.
    let mut c = Client::with_transport(Fake::new(vec![unhex("44000000")], 1));
    assert!(c.symbol_info_tick("EURUSD").is_err());
    // The next call must refuse rather than read a stale frame.
    assert!(matches!(
        c.symbol_info_tick("XAUUSD"),
        Err(ClientError::Poisoned)
    ));
}

#[test]
fn a_venue_status_does_not_poison() {
    // read_response consumed the whole frame before rejecting it, so the
    // stream is still aligned and the client stays usable.
    let frames = vec![unhex("08000000"), unhex("ac00000000000000")];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    assert!(c.symbol_info_tick("EURUSD").is_err());
    assert!(!matches!(
        c.symbol_info_tick("EURUSD"),
        Err(ClientError::Poisoned)
    ));
}

#[test]
fn a_tick_payload_of_the_wrong_size_is_refused() {
    // 68 bytes of payload where 60 are expected: a field was added or moved,
    // and decoding the first 60 would return plausible-but-wrong prices.
    let body = format!("ac00000001000000{}", "11".repeat(68));
    let frames = vec![unhex("4c000000"), unhex(&body)];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    assert!(matches!(
        c.symbol_info_tick("EURUSD"),
        Err(ClientError::PayloadSize { .. })
    ));
}

#[test]
fn credentials_are_refused_on_an_unidentified_server() {
    // The pipe name is derived by a published rule, so a local process can
    // create that name first and collect whatever a client sends. A client
    // built on a bare transport has not identified its server, so a login
    // must not put a password on the wire.
    let mut c = Client::with_transport(Fake::new(vec![], 0));
    let e = c.login(1234, "a-password", "a-server").unwrap_err();
    assert!(
        matches!(e, ClientError::ServerNotVerified),
        "expected a refusal, got {e}"
    );
}
