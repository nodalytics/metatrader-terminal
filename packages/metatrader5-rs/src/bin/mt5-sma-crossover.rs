//! A moving-average crossover, the shape one would write with the Python
//! package: connect, inspect the session, pull history, compute a signal, act
//! on it, repeat.
//!
//! It runs until interrupted.
//!
//! ```text
//! cargo run --release --bin mt5-sma-crossover                 # dry run, places nothing
//! MT5_LIVE=1 cargo run --release --bin mt5-sma-crossover      # places real orders
//! ```
//!
//! **A dry run is the default on purpose.** It walks the whole path and calls
//! `order_check` where it would call `order_send`, so the request is built and
//! validated by the terminal without reaching the venue. Nothing places an
//! order until `MT5_LIVE=1` is set, because an example that trades the
//! moment it is run is a trap.
//!
//! Environment:
//!   `MT5_SYMBOL`    default EURUSD
//!   `MT5_VOLUME`    default 0.01
//!   `MT5_TERMINAL`  full path to terminal64.exe; connects by path and may launch it
//!   `MT5_LOGIN` / `MT5_PASSWORD` / `MT5_SERVER`  log in first; needs MT5_TERMINAL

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

#[cfg(windows)]
const FAST: usize = 10;
#[cfg(windows)]
const SLOW: usize = 30;
#[cfg(windows)]
/// An example's own magic, so its orders never mingle with a real
/// strategy's. Change it before running this against anything that matters.
const MAGIC: u64 = 987_654;
#[cfg(windows)]
const POLL: Duration = Duration::from_secs(5);
#[cfg(windows)]
const TIMEOUT: Duration = Duration::from_secs(5);

#[cfg(windows)]
type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn env(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

/// The mean close of the last `n` bars.
#[cfg(windows)]
fn sma(bars: &[MqlRates], n: usize) -> Option<f64> {
    if bars.len() < n || n == 0 {
        return None;
    }
    let sum: f64 = bars[bars.len() - n..].iter().map(|b| b.close).sum();
    Some(sum / n as f64)
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bias {
    Long,
    Short,
}

/// Which way the fast average sits relative to the slow one.
#[cfg(windows)]
fn bias(bars: &[MqlRates]) -> Option<Bias> {
    let (f, s) = (sma(bars, FAST)?, sma(bars, SLOW)?);
    Some(if f > s { Bias::Long } else { Bias::Short })
}

#[cfg(windows)]
fn connect() -> Fallible<Client<metatrader5::pipe::PipeTransport>> {
    match std::env::var("MT5_TERMINAL") {
        Ok(path) => {
            println!("connecting to the terminal at {path}");
            // launch() connects to a terminal already running and starts one
            // that is not, so it covers both cases.
            let mut c = Client::launch(&path, TIMEOUT)?;
            if let (Ok(login), Ok(pw), Ok(server)) = (
                std::env::var("MT5_LOGIN"),
                std::env::var("MT5_PASSWORD"),
                std::env::var("MT5_SERVER"),
            ) {
                let account: i64 = login.parse()?;
                println!("logging in as {account} on {server}");
                // Only a connection whose server was verified accepts this,
                // which connecting by path is what establishes.
                let ok = c.login(account, &pw, &server)?;
                println!("login accepted: {ok}");
            }
            Ok(c)
        }
        Err(_) => {
            println!("no MT5_TERMINAL set; discovering a running terminal");
            Ok(Client::connect_auto(TIMEOUT)?)
        }
    }
}

#[cfg(windows)]
fn main() -> Fallible<()> {
    let symbol = env("MT5_SYMBOL", "EURUSD");
    let volume: f64 = env("MT5_VOLUME", "0.01").parse()?;
    let live = env("MT5_LIVE", "0") == "1";

    let mut mt5 = connect()?;
    println!("terminal build {}", mt5.handshake()?);

    let term = mt5.terminal_info()?;
    println!(
        "  {} build {}, connected={}",
        term.name, term.build, term.connected
    );
    if !term.trade_allowed {
        println!("  note: this terminal reports trading is not allowed");
    }

    let acct = mt5.account_info()?;
    println!(
        "  account {} on {}: {:.2} {} at 1:{}, equity {:.2}",
        acct.login, acct.server, acct.balance, acct.currency, acct.leverage, acct.equity
    );

    let sym = mt5.symbol_info(&symbol)?;
    println!(
        "  {}: {} digits, spread {}, volume {} to {} step {}",
        sym.name, sym.digits, sym.spread, sym.volume_min, sym.volume_max, sym.volume_step
    );
    if volume < sym.volume_min {
        return Err(format!(
            "volume {volume} is below the symbol's minimum {}",
            sym.volume_min
        )
        .into());
    }

    println!(
        "\n{} on {} with SMA {}/{}, {} lots, every {:?}",
        if live { "TRADING" } else { "dry run" },
        symbol,
        FAST,
        SLOW,
        volume,
        POLL
    );

    let mut last: Option<Bias> = None;
    loop {
        // One extra bar: the newest is still forming and should not decide.
        let bars = mt5.copy_rates_from_pos(&symbol, Timeframe::M1, 0, (SLOW + 2) as u32)?;
        let closed = &bars[..bars.len().saturating_sub(1)];

        let Some(now) = bias(closed) else {
            println!("waiting for {SLOW} closed bars, have {}", closed.len());
            std::thread::sleep(POLL);
            continue;
        };

        let positions = mt5.positions_get()?;
        let mine: Vec<_> = positions
            .iter()
            .filter(|p| p.magic == MAGIC && p.symbol == symbol)
            .collect();

        if last.is_some_and(|l| l != now) || (last.is_none() && mine.is_empty()) {
            let tick = mt5.symbol_info_tick(&symbol)?;
            let (side, price) = match now {
                Bias::Long => (OrderType::Buy, tick.ask),
                Bias::Short => (OrderType::Sell, tick.bid),
            };

            // Close what points the other way first. A hedging account opens a
            // second position from an opposite order rather than closing the
            // first, so each close names its ticket.
            for p in &mine {
                let (cs, cp) = if p.position_type == 0 {
                    (OrderType::Sell, tick.bid)
                } else {
                    (OrderType::Buy, tick.ask)
                };
                let mut close = TradeRequest::close(&symbol, p.ticket, cs, p.volume, cp);
                close.magic = MAGIC;
                close.comment = "sma close".into();
                if live {
                    let r = mt5.order_send(&close)?;
                    println!("  close {} -> {} {}", p.ticket, r.retcode, r.comment);
                } else {
                    let chk = mt5.order_check(&close)?;
                    println!(
                        "  would close {} -> check {} {} (margin {:.2})",
                        p.ticket, chk.retcode, chk.comment, chk.margin
                    );
                }
            }

            let mut req = TradeRequest::market(&symbol, side, volume, price);
            req.magic = MAGIC;
            req.comment = "sma entry".into();
            if live {
                let r = mt5.order_send(&req)?;
                println!(
                    "{:?} {} @ {} -> retcode {} {} (deal {})",
                    side, volume, price, r.retcode, r.comment, r.deal
                );
                if !r.is_done() {
                    println!("  not executed; leaving the bias unchanged so it retries");
                    std::thread::sleep(POLL);
                    continue;
                }
            } else {
                let chk = mt5.order_check(&req)?;
                println!(
                    "would {:?} {} @ {} -> check {} {} (margin {:.2}, free after {:.2})",
                    side, volume, price, chk.retcode, chk.comment, chk.margin, chk.margin_free
                );
            }
        }

        last = Some(now);
        let (f, s) = (sma(closed, FAST).unwrap(), sma(closed, SLOW).unwrap());
        println!(
            "{:?}  fast {:.5}  slow {:.5}  positions {}",
            now,
            f,
            s,
            mine.len()
        );
        std::thread::sleep(POLL);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this example needs a MetaTrader 5 terminal, so it runs on Windows");
    eprintln!("(under Wine, build for Windows and run the binary inside the prefix)");
    std::process::exit(1);
}
