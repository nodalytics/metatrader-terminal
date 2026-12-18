//! Scalping the short clocks: M1, M2, M3, M4 and M5 together.
//!
//! ```text
//! cargo run --release --bin mt5-scalp-timeframes                 # dry run, places nothing
//! MT5_LIVE=1 cargo run --release --bin mt5-scalp-timeframes      # places real orders
//! ```
//!
//! MetaTrader serves **21** timeframes, not the handful charting software puts
//! on a toolbar: every minute clock from M1 to M6, then M10, M12, M15, M20,
//! M30, H1 to H4, H6, H8, H12, D1, W1 and MN1. The odd ones are real - this
//! crate carries all 21, and a live terminal answered on every one of them.
//! This example uses the five at or below five minutes. The rule is the common
//! one: trade only when the short clocks agree with the longer, so a signal
//! must survive being looked at on more than one clock.
//!
//! ## The cost table it prints first
//!
//! A scalp pays the spread twice and keeps whatever is left of the move. The
//! shorter the clock, the smaller the move - and the spread does not shrink
//! with it, so the same cost eats a larger share of a shorter bar. This
//! example measures that for your symbol on each clock and prints it before
//! trading, because it is the number that decides whether any of this can pay.
//!
//! Measured on one venue, a round trip against the median M1 range, by class:
//!
//! ```text
//!   a large-cap crypto     14%      a synthetic index        18%
//!   gold                   21%      another synthetic        34%
//!   a major FX pair        50%      a second major           55%
//!   a volatility index     56%      a mid-cap crypto         89%
//! ```
//!
//! Those are costs, not edges: at 50% the rule must be right about the
//! remaining half often enough to pay for being wrong, and at 89% there is
//! nothing left to be right about. Your venue will differ, and its instrument
//! names will too - that is why this measures rather than assumes.
//!
//! Environment:
//!   `MT5_SYMBOL`              default BTCUSD, the cheapest clock measured above
//!   `MT5_VOLUME`              default 0.01
//!   `MT5_MAX_COST_FRACTION`   refuse to trade above this, default 0.35
//!   `MT5_TERMINAL`            full path to terminal64.exe
//!   `MT5_LOGIN` / `MT5_PASSWORD` / `MT5_SERVER`  log in first

#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use metatrader5::client::Client;
#[cfg(windows)]
use metatrader5::constants::{OrderType, Timeframe};
#[cfg(windows)]
use metatrader5::trade::TradeRequest;
#[cfg(windows)]
use metatrader5::types::MqlRates;

/// Every clock at or below five minutes.
#[cfg(windows)]
const CLOCKS: [(Timeframe, &str); 5] = [
    (Timeframe::M1, "M1"),
    (Timeframe::M2, "M2"),
    (Timeframe::M3, "M3"),
    (Timeframe::M4, "M4"),
    (Timeframe::M5, "M5"),
];

#[cfg(windows)]
const FAST: usize = 5;
#[cfg(windows)]
const SLOW: usize = 20;
#[cfg(windows)]
const MAGIC: u64 = 987_656;
#[cfg(windows)]
const TIMEOUT: Duration = Duration::from_secs(5);
#[cfg(windows)]
const POLL: Duration = Duration::from_secs(10);

#[cfg(windows)]
type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn env(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

#[cfg(windows)]
fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

#[cfg(windows)]
fn sma(bars: &[MqlRates], n: usize) -> Option<f64> {
    if bars.len() < n || n == 0 {
        return None;
    }
    Some(bars[bars.len() - n..].iter().map(|b| b.close).sum::<f64>() / n as f64)
}

/// +1 when the fast mean sits above the slow one, -1 below, 0 when a clock
/// has too little history to say.
#[cfg(windows)]
fn vote(bars: &[MqlRates]) -> i32 {
    match (sma(bars, FAST), sma(bars, SLOW)) {
        (Some(f), Some(s)) if f > s => 1,
        (Some(f), Some(s)) if f < s => -1,
        _ => 0,
    }
}

/// The newest bar is still forming, so it must not vote.
#[cfg(windows)]
fn closed(bars: &[MqlRates]) -> &[MqlRates] {
    &bars[..bars.len().saturating_sub(1)]
}

#[cfg(windows)]
fn connect() -> Fallible<Client<metatrader5::pipe::PipeTransport>> {
    match std::env::var("MT5_TERMINAL") {
        Ok(path) => {
            let mut c = Client::launch(&path, TIMEOUT)?;
            if let (Ok(login), Ok(pw), Ok(server)) = (
                std::env::var("MT5_LOGIN"),
                std::env::var("MT5_PASSWORD"),
                std::env::var("MT5_SERVER"),
            ) {
                c.login(login.parse()?, &pw, &server)?;
            }
            Ok(c)
        }
        Err(_) => Ok(Client::connect_auto(TIMEOUT)?),
    }
}

#[cfg(windows)]
fn main() -> Fallible<()> {
    let symbol = env("MT5_SYMBOL", "BTCUSD");
    let volume: f64 = env("MT5_VOLUME", "0.01").parse()?;
    let max_cost: f64 = env("MT5_MAX_COST_FRACTION", "0.35").parse()?;
    let live = env("MT5_LIVE", "0") == "1";

    let mut mt5 = connect()?;
    println!("terminal build {}", mt5.handshake()?);
    mt5.symbol_select(&symbol, true)?;

    let sym = mt5.symbol_info(&symbol)?;
    let dp = sym.digits as usize;
    let tick = mt5.symbol_info_tick(&symbol)?;
    // The live quote, not the symbol's spread field, which is in points.
    let spread = tick.ask - tick.bid;
    let round_trip = 2.0 * spread;
    println!(
        "{}: {} digits, spread {:.*}, a round trip costs {:.*}",
        sym.name, sym.digits, dp, spread, dp, round_trip
    );

    println!("\nwhat a round trip costs on each clock:");
    println!(
        "  {:<5} {:>12} {:>12} {:>9}",
        "clock", "median range", "round trip", "of range"
    );
    let mut cheapest: Option<(Timeframe, &str, f64)> = None;
    for (tf, label) in CLOCKS {
        let bars = mt5.copy_rates_from_pos(&symbol, tf, 1, 300)?;
        let mut ranges: Vec<f64> = bars.iter().map(|b| b.high - b.low).collect();
        let range = median(&mut ranges);
        let frac = if range > 0.0 {
            round_trip / range
        } else {
            f64::INFINITY
        };
        println!(
            "  {label:<5} {:>12.*} {:>12.*} {:>8.0}%",
            dp,
            range,
            dp,
            round_trip,
            frac * 100.0
        );
        if cheapest.is_none_or(|(_, _, best)| frac < best) {
            cheapest = Some((tf, label, frac));
        }
    }

    let (clock, clock_label, clock_cost) = cheapest.expect("five clocks were measured");
    println!(
        "\ncheapest clock here is {clock_label}, at {:.0}% of its range",
        clock_cost * 100.0
    );

    if clock_cost > max_cost {
        println!(
            "\nREFUSING to trade: even {clock_label} costs {:.0}% of its own range, above \
             the {:.0}% limit in MT5_MAX_COST_FRACTION.",
            clock_cost * 100.0,
            max_cost * 100.0
        );
        println!("Try a cheaper instrument, or a longer clock, before raising that limit.");
        return Ok(());
    }

    println!(
        "\n{} {} on {clock_label}, entering only when all five clocks agree, {} lots, every {:?}",
        if live { "TRADING" } else { "dry run" },
        symbol,
        volume,
        POLL
    );

    loop {
        // Every clock votes; only unanimity trades. SLOW+2 bars so the newest
        // can be dropped and SLOW still remain.
        let mut votes = Vec::new();
        for (tf, label) in CLOCKS {
            let bars = mt5.copy_rates_from_pos(&symbol, tf, 0, (SLOW + 2) as u32)?;
            votes.push((label, vote(closed(&bars))));
        }
        let agreed = votes[0].1;
        let unanimous = agreed != 0 && votes.iter().all(|(_, v)| *v == agreed);

        let positions = mt5.positions_get()?;
        let mine: Vec<_> = positions
            .iter()
            .filter(|p| p.magic == MAGIC && p.symbol == symbol)
            .collect();

        let line: Vec<String> = votes
            .iter()
            .map(|(l, v)| {
                format!(
                    "{l}{}",
                    if *v > 0 {
                        "+"
                    } else if *v < 0 {
                        "-"
                    } else {
                        "."
                    }
                )
            })
            .collect();
        println!(
            "{}  {}  positions {}",
            line.join(" "),
            if unanimous { "AGREED" } else { "split" },
            mine.len()
        );

        if unanimous && mine.is_empty() {
            let t = mt5.symbol_info_tick(&symbol)?;
            let (side, price) = if agreed > 0 {
                (OrderType::Buy, t.ask)
            } else {
                (OrderType::Sell, t.bid)
            };
            let mut req = TradeRequest::market(&symbol, side, volume, price);
            req.magic = MAGIC;
            req.comment = format!("scalp {clock_label}");
            if live {
                let r = mt5.order_send(&req)?;
                println!(
                    "  {side:?} {volume} @ {price} -> {} {}",
                    r.retcode, r.comment
                );
            } else {
                let chk = mt5.order_check(&req)?;
                println!(
                    "  would {side:?} {volume} @ {price} -> check {} {} (margin {:.2})",
                    chk.retcode, chk.comment, chk.margin
                );
            }
        } else if !unanimous && !mine.is_empty() {
            // The clocks no longer agree, so the reason for the position is
            // gone. Close by ticket: on a hedging account an opposite order
            // opens a second position instead of closing the first.
            let t = mt5.symbol_info_tick(&symbol)?;
            for p in &mine {
                let (cs, cp) = if p.position_type == 0 {
                    (OrderType::Sell, t.bid)
                } else {
                    (OrderType::Buy, t.ask)
                };
                let mut close = TradeRequest::close(&symbol, p.ticket, cs, p.volume, cp);
                close.magic = MAGIC;
                close.comment = "scalp exit".into();
                if live {
                    let r = mt5.order_send(&close)?;
                    println!("  close {} -> {} {}", p.ticket, r.retcode, r.comment);
                } else {
                    let chk = mt5.order_check(&close)?;
                    println!("  would close {} -> check {}", p.ticket, chk.retcode);
                }
            }
        }

        let _ = clock; // the clock chosen above names the comment; the vote uses all five
        std::thread::sleep(POLL);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this example needs a MetaTrader 5 terminal, so it runs on Windows");
    std::process::exit(1);
}
