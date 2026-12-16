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

#[test]
#[ignore = "needs a running MT5 terminal"]
fn the_account_and_terminal_decode_from_a_live_terminal() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    let t = c.terminal_info().unwrap();
    assert!(t.build >= 6000, "build {} looks wrong", t.build);
    assert!(!t.name.is_empty(), "terminal name should not be empty");
    assert!(
        t.path.contains(":\\") && !t.data_path.is_empty(),
        "path should be an absolute Windows path"
    );

    let a = c.account_info().unwrap();
    assert!(a.login > 0, "a live account has a login");
    assert_eq!(a.currency.len(), 3, "a currency code is three letters");
    assert!(a.leverage > 0, "a live account has leverage");
    // equity = balance + floating profit, whatever the account holds.
    assert!((a.equity - (a.balance + a.profit)).abs() < 0.01);
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn the_trade_collections_decode_from_a_live_terminal() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    // These may legitimately be empty; decoding without error is the claim.
    let ps = c.positions_get().unwrap();
    for p in &ps {
        assert!(!p.symbol.is_empty(), "a position names its symbol");
        assert!(p.volume > 0.0, "a position has volume");
        assert!(p.price_open > 0.0, "a position has an open price");
    }

    let os = c.orders_get().unwrap();
    for o in &os {
        assert!(!o.symbol.is_empty(), "an order names its symbol");
        assert!(o.ticket > 0, "an order has a ticket");
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let ds = c.history_deals(now - 7 * 24 * 3600, now + 3600).unwrap();
    for d in &ds {
        assert!(d.ticket > 0, "a deal has a ticket");
        assert!(d.time > 0, "a deal has a time");
    }
    println!(
        "live: {} positions, {} orders, {} deals",
        ps.len(),
        os.len(),
        ds.len()
    );
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn a_symbol_decodes_from_a_live_terminal() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();
    let s = c.symbol_info("EURUSD").unwrap();

    assert_eq!(s.name, "EURUSD");
    assert_eq!(s.currency_base, "EUR");
    assert_eq!(s.currency_profit, "USD");
    assert_eq!(s.digits, 5);
    assert!(s.bid > 0.0 && s.ask >= s.bid, "a live quote is ordered");
    // The spread field must agree with the quote in the same payload: this
    // is what proved the alignment rather than any single field matching.
    let derived = ((s.ask - s.bid) / s.point).round() as u32;
    assert_eq!(
        derived, s.spread,
        "derived spread {derived} should equal the spread field {}",
        s.spread
    );
    assert!(s.volume_min > 0.0, "a tradable symbol has a minimum volume");
    println!(
        "live symbol: digits {} spread {} point {}",
        s.digits, s.spread, s.point
    );
}

#[test]
#[ignore = "needs a running MT5 terminal, and places a real order"]
fn an_order_round_trip_executes_and_closes() {
    use metatrader5::constants::OrderType;
    use metatrader5::trade::TradeRequest;

    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    const PROBE_MAGIC: u64 = 987_654;
    let sym = c.symbol_info("EURUSD").unwrap();
    let volume = sym.volume_min;

    // order_check first: it validates the same record without placing it, so a
    // malformed request fails here rather than at the venue.
    let tick = c.symbol_info_tick("EURUSD").unwrap();
    let mut req = TradeRequest::market("EURUSD", OrderType::Buy, volume, tick.ask);
    req.magic = PROBE_MAGIC;
    req.comment = "rust round trip".into();
    let chk = c.order_check(&req).unwrap();
    assert!(
        chk.is_valid(),
        "order_check refused the request: {} {}",
        chk.retcode,
        chk.comment
    );
    // The margin figures are a projection of the state this trade would leave,
    // so free margin must fall short of the balance by the margin it takes.
    assert!(chk.margin > 0.0, "a market order requires margin");
    assert!(
        (chk.margin_free - (chk.balance - chk.margin)).abs() < 0.01,
        "margin_free {} should be balance {} less margin {}",
        chk.margin_free,
        chk.balance,
        chk.margin
    );

    let sent = c.order_send(&req).unwrap();
    assert!(
        sent.is_done(),
        "order_send returned {} ({})",
        sent.retcode,
        sent.comment
    );
    assert!(sent.deal > 0, "an executed deal has a ticket");
    assert_eq!(sent.volume, volume);
    assert!(sent.price > 0.0);

    // Close it by ticket: this account hedges, so an opposite order without a
    // ticket opens a second position instead of closing the first.
    let mine: Vec<_> = c
        .positions_get()
        .unwrap()
        .into_iter()
        .filter(|p| p.magic == PROBE_MAGIC)
        .collect();
    assert_eq!(mine.len(), 1, "exactly the position this test opened");

    let t2 = c.symbol_info_tick("EURUSD").unwrap();
    let mut close = TradeRequest::close(
        "EURUSD",
        mine[0].ticket,
        OrderType::Sell,
        mine[0].volume,
        t2.bid,
    );
    close.magic = PROBE_MAGIC;
    let closed = c.order_send(&close).unwrap();
    assert!(
        closed.is_done(),
        "the close returned {} ({})",
        closed.retcode,
        closed.comment
    );

    let left = c
        .positions_get()
        .unwrap()
        .into_iter()
        .filter(|p| p.magic == PROBE_MAGIC)
        .count();
    assert_eq!(left, 0, "the probe must leave nothing open");
}

/// `login` (cmd 5) against the real terminal.
///
/// Credentials come from the environment, never from the source. The run
/// re-authenticates the terminal, so it finishes by logging back in to the
/// account it found, leaving the session as it was.
#[test]
#[ignore = "needs credentials in the environment, and re-authenticates the terminal"]
fn login_accepts_the_right_password_and_refuses_a_wrong_one() {
    let _guard = terminal();
    let path = std::env::var("MT5_TERMINAL").expect("MT5_TERMINAL");
    let account: i64 = std::env::var("MT5_LOGIN")
        .expect("MT5_LOGIN")
        .parse()
        .expect("MT5_LOGIN is a number");
    let password = std::env::var("MT5_PASSWORD").expect("MT5_PASSWORD");
    let server = std::env::var("MT5_SERVER").expect("MT5_SERVER");

    // login refuses an unverified connection, so connect by the path we
    // trust rather than by discovery.
    let mut c = Client::connect_to_terminal(&path, Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    let before = c.account_info().unwrap();
    assert_eq!(
        before.login, account,
        "the terminal is on a different account than the environment names"
    );

    assert!(
        c.login(account, &password, &server).unwrap(),
        "the right password was refused"
    );
    let after = c.account_info().unwrap();
    assert_eq!(after.login, account);
    assert!(c.terminal_info().unwrap().connected, "still connected");

    // The negative control. Without it, a login that ignored its arguments
    // and always reported success would pass the assertion above.
    let refused = c
        .login(account, &format!("{password}-wrong"), &server)
        .unwrap();

    // Leave the session as it was found, whatever the control did.
    let restored = c.login(account, &password, &server).unwrap();

    assert!(!refused, "a wrong password was accepted");
    assert!(restored, "could not log back in after the control");
    assert_eq!(c.account_info().unwrap().login, account);
}

/// The four string buffers that no capture had ever filled.
///
/// `basis`, `category`, `formula` and `isin` were all empty in every payload
/// seen while the layout was derived, so they were placed by packing alone. An
/// equity fills two of them, which pins the other two by arithmetic: `basis`
/// runs from the end of the f64 block to the start of `category`, and `formula`
/// runs from the end of `exchange` to the start of `isin`, both with no slack.
#[test]
#[ignore = "needs a running MT5 terminal carrying equities"]
fn an_equity_fills_the_string_buffers_that_were_placed_by_packing() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    let Ok(s) = c.symbol_info("AAL.OQ") else {
        eprintln!("this venue carries no AAL.OQ; skipping");
        return;
    };

    // An ISIN is twelve characters: two letters, nine alphanumerics, a check
    // digit. Reading one at all means the offset and width are both right.
    assert_eq!(s.isin.len(), 12, "isin was {:?}", s.isin);
    assert!(
        s.isin.chars().all(|ch| ch.is_ascii_alphanumeric()),
        "isin was {:?}",
        s.isin
    );
    assert!(!s.category.is_empty(), "category was empty");

    // The neighbours that bracket the two fields no symbol here fills.
    assert!(!s.exchange.is_empty(), "exchange brackets formula");
    assert_eq!(s.name, "AAL.OQ");
    assert!(s.path.contains("AAL.OQ"), "path was {:?}", s.path);

    // A buffer read at the wrong offset picks up its neighbour's text, so
    // these must not have bled into each other.
    assert!(!s.category.contains(&s.isin), "category ran into isin");
    assert!(
        !s.description.contains(&s.isin),
        "description ran into isin"
    );
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn every_total_agrees_with_the_collection_it_counts() {
    // A count and a list of records are decoded by different paths, so their
    // agreeing is a real check on both. A wrong offset in either shows up here.
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    assert_eq!(
        c.positions_total().unwrap() as usize,
        c.positions_get().unwrap().len(),
        "positions_total disagrees with positions_get"
    );
    assert_eq!(
        c.orders_total().unwrap() as usize,
        c.orders_get().unwrap().len(),
        "orders_total disagrees with orders_get"
    );

    let now = c.symbol_info_tick("EURUSD").unwrap().time;
    let from = now - 30 * 24 * 3600;
    assert_eq!(
        c.history_orders_total(from, now).unwrap() as usize,
        c.history_orders_get(from, now).unwrap().len(),
        "history_orders_total disagrees with history_orders_get"
    );
    assert_eq!(
        c.history_deals_total(from, now).unwrap() as usize,
        c.history_deals(from, now).unwrap().len(),
        "history_deals_total disagrees with history_deals"
    );

    // symbols_get is megabytes, so only the count is checked by identity here.
    assert!(c.symbols_total().unwrap() > 0, "no symbols at all");
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn the_margin_calculation_agrees_with_the_order_check() {
    use metatrader5::constants::OrderType;
    use metatrader5::trade::TradeRequest;

    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    let s = c.symbol_info("EURUSD").unwrap();
    let t = c.symbol_info_tick("EURUSD").unwrap();

    // Two independent commands for the same quantity: 162 computes it, 160
    // reports it as part of validating a request. They must agree.
    let calc = c
        .order_calc_margin(OrderType::Buy, "EURUSD", s.volume_min, t.ask)
        .unwrap();
    let chk = c
        .order_check(&TradeRequest::market(
            "EURUSD",
            OrderType::Buy,
            s.volume_min,
            t.ask,
        ))
        .unwrap();

    assert!(calc > 0.0, "a buy requires margin");
    assert!(
        (calc - chk.margin).abs() < 0.01,
        "order_calc_margin {calc} disagrees with order_check {}",
        chk.margin
    );

    // Profit over a known distance, in the direction of the trade, is positive.
    let up = c
        .order_calc_profit(OrderType::Buy, "EURUSD", s.volume_min, t.ask, t.ask + 0.001)
        .unwrap();
    let down = c
        .order_calc_profit(OrderType::Buy, "EURUSD", s.volume_min, t.ask, t.ask - 0.001)
        .unwrap();
    assert!(up > 0.0, "a buy that rises should profit, got {up}");
    assert!(down < 0.0, "a buy that falls should lose, got {down}");
    assert!((up + down).abs() < 0.01, "the two should be symmetric");
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn the_three_rate_commands_return_the_same_bars() {
    // 106, 107 and 108 reach the same series by different arguments, so the
    // bars they return for one interval must match.
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();

    let by_pos = c
        .copy_rates_from_pos("EURUSD", Timeframe::H1, 0, 5)
        .unwrap();
    assert!(!by_pos.is_empty(), "no bars by position");

    let oldest = by_pos.first().unwrap().time;
    let newest = by_pos.last().unwrap().time;

    let by_range = c
        .copy_rates_range("EURUSD", Timeframe::H1, oldest, newest)
        .unwrap();
    assert_eq!(
        by_range.len(),
        by_pos.len(),
        "the range covering the same bars returned a different count"
    );
    assert_eq!(by_range.first().unwrap().time, oldest);
    assert_eq!(by_range.last().unwrap().close, by_pos.last().unwrap().close);

    let by_from = c
        .copy_rates_from("EURUSD", Timeframe::H1, newest, 3)
        .unwrap();
    assert!(!by_from.is_empty(), "no bars from a time");
    assert!(
        by_from.iter().all(|b| b.time <= newest + 3600),
        "copy_rates_from returned bars past the time asked for"
    );
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn version_reports_the_same_build_as_the_handshake() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    let handshake_build = c.handshake().unwrap();
    let (version, build, date) = c.version().unwrap();

    assert_eq!(
        build, handshake_build,
        "version and handshake disagree on the build"
    );
    assert!(version >= 500, "version was {version}");
    assert!(!date.is_empty(), "no build date");
}

#[test]
#[ignore = "needs a running MT5 terminal"]
fn selecting_a_symbol_makes_it_readable() {
    let _guard = terminal();
    let mut c = Client::connect_auto(Duration::from_secs(5)).unwrap();
    c.handshake().unwrap();
    // Selecting one already in Market Watch must not fail, and must leave it
    // readable.
    c.symbol_select("EURUSD", true).unwrap();
    assert_eq!(c.symbol_info("EURUSD").unwrap().name, "EURUSD");
}
