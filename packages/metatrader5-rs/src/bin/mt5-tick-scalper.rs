//! Trading from the tick stream rather than from bars: react to every quote
//! the terminal publishes, with no bar boundary to wait for.
//!
//! ```text
//! cargo run --release --bin mt5-tick-scalper                 # dry run, places nothing
//! MT5_LIVE=1 cargo run --release --bin mt5-tick-scalper      # places real orders
//! ```
//!
//! **A dry run is the default on purpose**, as in `mt5-sma-crossover`: the whole
//! path runs and `order_check` stands in for `order_send`.
//!
//! ## Read this before trading it
//!
//! The rule here is deliberately the simplest thing that reacts to a tick, and
//! it is **not** an edge. Two measured properties of a venue decide whether any
//! tick rule can pay, and this example prints both for the symbol you point it
//! at, so you can see them before you risk anything:
//!
//! - **How often the price actually moves.** A client that answers in
//!   microseconds buys nothing if quotes arrive a few times a second. The
//!   venue, not the client, sets your reaction floor.
//! - **What a round trip costs against the move you are trying to catch.**
//!   Crossing the spread twice is the entire cost of a scalp, and when that is
//!   a large fraction of the distance price travels between ticks, no rule
//!   applied to those ticks can come out ahead.
//!
//! Both numbers are printed once at start-up and the loop refuses to trade if
//! the cost is above `MT5_MAX_COST_FRACTION`. That guard is the honest part of
//! this example.
//!
//! Environment:
//!   `MT5_SYMBOL`              default EURUSD
//!   `MT5_VOLUME`              default 0.01
//!   `MT5_TICKS`               ticks of momentum before acting, default 3
//!   `MT5_MAX_COST_FRACTION`   refuse to trade above this, default 0.5
//!   `MT5_TERMINAL`            full path to terminal64.exe
//!   `MT5_LOGIN` / `MT5_PASSWORD` / `MT5_SERVER`  log in first

#[cfg(windows)]
use std::time::{Duration, Instant};

#[cfg(windows)]
use metatrader5::client::Client;
#[cfg(windows)]
use metatrader5::constants::OrderType;
#[cfg(windows)]
use metatrader5::stream::TickStream;
#[cfg(windows)]
use metatrader5::trade::TradeRequest;
#[cfg(windows)]
use metatrader5::types::MqlTick;

#[cfg(windows)]
const MAGIC: u64 = 987_655;
#[cfg(windows)]
const TIMEOUT: Duration = Duration::from_secs(5);
/// Long enough to see the real quote cadence, short enough to start promptly.
#[cfg(windows)]
const SURVEY: Duration = Duration::from_secs(20);

#[cfg(windows)]
type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

#[cfg(windows)]
fn env(key: &str, fallback: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| fallback.to_string())
}

/// What the venue offers on this symbol: how fast quotes arrive, and what a
/// round trip costs against the distance price covers between them.
#[cfg(windows)]
struct Survey {
    ticks: usize,
    per_second: f64,
    median_spread: f64,
    median_step: f64,
}

#[cfg(windows)]
impl Survey {
    /// A round trip crosses the spread twice.
    fn round_trip(&self) -> f64 {
        2.0 * self.median_spread
    }

    /// The cost as a fraction of one tick's move. Above 1.0, a perfectly
    /// timed single-tick scalp still loses.
    fn cost_fraction(&self) -> f64 {
        if self.median_step > 0.0 {
            self.round_trip() / self.median_step
        } else {
            f64::INFINITY
        }
    }
}

/// Watch the stream without trading, to learn what it actually does.
#[cfg(windows)]
fn survey(stream: &mut TickStream<metatrader5::pipe::PipeTransport>) -> Fallible<Survey> {
    let started = Instant::now();
    let mut seen: Vec<MqlTick> = Vec::new();
    while started.elapsed() < SURVEY {
        seen.extend(stream.poll()?);
        std::thread::sleep(Duration::from_millis(100));
    }

    let mut spreads: Vec<f64> = seen
        .iter()
        .map(|t| t.ask - t.bid)
        .filter(|s| *s > 0.0)
        .collect();
    // The move between consecutive ticks, which is what a tick rule trades.
    let mut steps: Vec<f64> = seen
        .windows(2)
        .map(|w| (w[1].bid - w[0].bid).abs())
        .filter(|s| *s > 0.0)
        .collect();
    spreads.sort_by(f64::total_cmp);
    steps.sort_by(f64::total_cmp);

    let median = |v: &[f64]| if v.is_empty() { 0.0 } else { v[v.len() / 2] };
    Ok(Survey {
        ticks: seen.len(),
        per_second: seen.len() as f64 / SURVEY.as_secs_f64(),
        median_spread: median(&spreads),
        median_step: median(&steps),
    })
}

/// How many of the last ticks moved the same way. The simplest thing that
/// reacts to a tick, and no more than that.
#[cfg(windows)]
fn run_length(recent: &[MqlTick]) -> (i32, usize) {
    let mut dir = 0i32;
    let mut len = 0usize;
    for w in recent.windows(2) {
        let step = match w[1].bid.partial_cmp(&w[0].bid) {
            Some(std::cmp::Ordering::Greater) => 1,
            Some(std::cmp::Ordering::Less) => -1,
            _ => 0,
        };
        if step == 0 {
            continue;
        }
        if step == dir {
            len += 1;
        } else {
            dir = step;
            len = 1;
        }
    }
    (dir, len)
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
    let symbol = env("MT5_SYMBOL", "EURUSD");
    let volume: f64 = env("MT5_VOLUME", "0.01").parse()?;
    let need: usize = env("MT5_TICKS", "3").parse()?;
    let max_cost: f64 = env("MT5_MAX_COST_FRACTION", "0.5").parse()?;
    let live = env("MT5_LIVE", "0") == "1";

    let mut mt5 = connect()?;
    println!("terminal build {}", mt5.handshake()?);
    // A symbol absent from Market Watch answers nothing useful until selected.
    mt5.symbol_select(&symbol, true)?;

    let sym = mt5.symbol_info(&symbol)?;
    println!(
        "{}: {} digits, volume {} to {} step {}",
        sym.name, sym.digits, sym.volume_min, sym.volume_max, sym.volume_step
    );

    let start = mt5.symbol_info_tick(&symbol)?.time_msc;
    let mut stream = TickStream::new(mt5, &symbol, start);

    println!("\nsurveying {symbol} for {SURVEY:?} before trading anything");
    let s = survey(&mut stream)?;
    println!(
        "  {} ticks, {:.1}/s, one every {:.0} ms",
        s.ticks,
        s.per_second,
        if s.per_second > 0.0 {
            1000.0 / s.per_second
        } else {
            f64::INFINITY
        }
    );
    println!(
        "  median spread {:.*}, median move between ticks {:.*}",
        sym.digits as usize, s.median_spread, sym.digits as usize, s.median_step
    );
    println!(
        "  a round trip costs {:.*} = {:.0}% of one tick's move",
        sym.digits as usize,
        s.round_trip(),
        s.cost_fraction() * 100.0
    );

    if s.ticks < 2 {
        return Err(format!(
            "{symbol} published {} ticks in {SURVEY:?}; nothing to trade on",
            s.ticks
        )
        .into());
    }
    if s.cost_fraction() > max_cost {
        println!(
            "\nREFUSING to trade: the round trip is {:.0}% of a tick's move, above the \
             {:.0}% limit in MT5_MAX_COST_FRACTION.",
            s.cost_fraction() * 100.0,
            max_cost * 100.0
        );
        println!("Raise that limit only if you can say what pays for the difference.");
        return Ok(());
    }

    println!(
        "\n{} {} on {need} ticks of momentum, {} lots",
        if live { "TRADING" } else { "dry run" },
        symbol,
        volume
    );

    let mut recent: Vec<MqlTick> = Vec::new();
    loop {
        let fresh = stream.poll()?;
        if fresh.is_empty() {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        recent.extend(fresh);
        // Keep only what the rule can see, so memory does not grow all session.
        let keep = need + 2;
        if recent.len() > keep {
            recent.drain(..recent.len() - keep);
        }

        let (dir, len) = run_length(&recent);
        if len < need || dir == 0 {
            continue;
        }

        let tick = recent.last().unwrap();
        let (side, price) = if dir > 0 {
            (OrderType::Buy, tick.ask)
        } else {
            (OrderType::Sell, tick.bid)
        };

        let mut req = TradeRequest::market(&symbol, side, volume, price);
        req.magic = MAGIC;
        req.comment = "tick scalp".into();

        if live {
            let client = stream.client_mut();
            let r = client.order_send(&req)?;
            println!(
                "{dir:+} x{len} -> {side:?} @ {price} retcode {} {}",
                r.retcode, r.comment
            );
        } else {
            let client = stream.client_mut();
            let chk = client.order_check(&req)?;
            println!(
                "{dir:+} x{len} -> would {side:?} @ {price}, check {} {} (margin {:.2})",
                chk.retcode, chk.comment, chk.margin
            );
        }
        recent.clear();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("this example needs a MetaTrader 5 terminal, so it runs on Windows");
    std::process::exit(1);
}
