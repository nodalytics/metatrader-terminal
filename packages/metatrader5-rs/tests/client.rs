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

#[test]
fn a_version_reply_claiming_a_huge_date_does_not_panic() {
    // The terminal states the date's character count, and the client multiplies
    // it. On a 64-bit host that product cannot wrap and the length check
    // already catches it, so this test passes with or without the checked
    // arithmetic - it pins the behaviour (no date, no panic) rather than
    // proving the 32-bit fix, which no test on this host can exercise.
    // frame: length 20, cmd 1, status 1, then version 500, build 6411 and an
    // impossible character count.
    let frames = vec![
        unhex("14000000"),
        unhex("0100000001000000f40100000b190000ffffffff"),
    ];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    let (version, build, date) = c.version().unwrap();
    assert_eq!((version, build), (500, 6411));
    assert_eq!(date, "", "an impossible length should yield no date");
}

#[test]
fn a_symbol_with_no_book_is_refused_rather_than_erroring() {
    // 191 answers a symbol that serves no depth with status 0xffffffff. That is
    // the venue saying no, not a transport fault, so it must not surface as an
    // error - and acceptance carries no payload, so a client reading a payload
    // byte can never report true.
    let frames = vec![unhex("08000000"), unhex("bf000000ffffffff")];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    assert!(
        !c.market_book_add("EURUSD").unwrap(),
        "a refusal is Ok(false), not an error"
    );
}

#[test]
fn an_accepted_subscription_reports_true_despite_an_empty_payload() {
    let frames = vec![unhex("08000000"), unhex("bf00000001000000")];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    assert!(
        c.market_book_add("FILUSD").unwrap(),
        "status 1 with no payload is acceptance"
    );
}

#[test]
fn no_depth_right_now_reads_as_an_empty_book() {
    // 193 reports "no book" as status 0xfffffffe rather than a zero-length
    // array, which a caller should see as an empty book.
    let frames = vec![unhex("08000000"), unhex("c1000000feffffff")];
    let mut c = Client::with_transport(Fake::new(frames, 2));
    assert!(c.market_book_get("EURUSD").unwrap().is_empty());
}

#[test]
fn the_prelude_carries_what_a_strategy_needs() {
    // A compile-time check that the prelude is sufficient on its own: if one
    // of these stops being re-exported, this stops building.
    use metatrader5::prelude::*;

    let _: Duration = Timeframe::M5.duration();
    let _ = TradeRequest::market("EURUSD", OrderType::Buy, 0.01, 1.07);
    let _: fn(u32) -> Option<Timeframe> = Timeframe::from_u32;
    // Named so a caller can match on a refusal without hunting for the module.
    fn _takes_errors(_: ClientError, _: CodecError) {}
}

#[test]
fn a_client_over_a_borrowed_transport_says_it_cannot_reconnect() {
    // The crate tells a caller to "reconnect" when the stream desynchronises.
    // One built from a caller's own transport cannot, and must say so rather
    // than appearing to succeed.
    let c = Client::with_transport(Fake::new(vec![], 0));
    assert!(
        !c.can_reconnect(),
        "a wrapped transport is not one this crate can reopen"
    );
    assert_eq!(c.verified_terminal(), None, "nothing was verified");
}

#[test]
fn what_was_required_is_kept_apart_from_what_was_proven() {
    // These differ exactly when a check failed, and the field holding the
    // requirement is only touched by Windows-only code - so without a reader
    // in the portable impl it is dead on Linux, which -D warnings rejects.
    // CI caught that; a Windows-only clippy run cannot.
    let c = Client::with_transport(Fake::new(vec![], 0));
    assert_eq!(c.required_terminal(), None, "nothing was required");
    assert_eq!(c.verified_terminal(), None, "so nothing was proven");
}
