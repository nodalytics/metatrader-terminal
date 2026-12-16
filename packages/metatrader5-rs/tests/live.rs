#![cfg(windows)]
//! These need a running MT5 terminal, so they are ignored by default.
//! Run with: cargo test --test live -- --ignored

use metatrader5::client::Client;
use metatrader5::constants::Timeframe;
use metatrader5::pipe::find_terminal_pipes;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// The terminal answers one client at a time: run these in parallel and one
/// of them fails, which test one varying per run. Every test here takes this
/// lock, so the file is safe to run without `--test-threads=1`.
fn terminal() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    match LOCK.get_or_init(|| Mutex::new(())).lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn discovery_finds_the_running_terminal() {
    let _guard = terminal();
    // Task 4's unit test passes vacuously with no terminal; this one does not.
    assert!(!find_terminal_pipes().unwrap().is_empty());
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn handshake_reports_the_terminal_build() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    assert_eq!(c.handshake().unwrap(), 6411);
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn a_live_tick_is_plausible() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();
    let t = c.symbol_info_tick("EURUSD").unwrap();
    assert!(t.ask >= t.bid && t.bid > 0.0 && t.time > 1_700_000_000);
    assert_eq!(t.time_msc / 1000, t.time);
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn live_rates_are_consecutive() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();
    let bars = c
        .copy_rates_from_pos("EURUSD", Timeframe::M1, 0, 3)
        .unwrap();
    assert_eq!(bars.len(), 3);
    for pair in bars.windows(2) {
        let gap = pair[1].time - pair[0].time;
        // The venue omits a bar for any minute with no ticks, so bars are not
        // guaranteed contiguous - only ordered and on the minute boundary.
        assert!(gap > 0, "bars must be ordered, saw a gap of {gap}");
        assert_eq!(
            gap % 60,
            0,
            "an M1 bar must land on a minute, gap was {gap}"
        );
        assert!(pair[0].high >= pair[0].low);
        assert!(pair[0].high >= pair[0].open && pair[0].low <= pair[0].open);
    }
}
