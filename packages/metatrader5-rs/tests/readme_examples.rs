//! The README's examples, compiled.
//!
//! A README whose examples do not compile is worse than none, so each block
//! appears here as a function that is built and never called. It needs a
//! terminal to *run*, which is why nothing calls it; the value is that a
//! signature change breaks the build instead of rotting the documentation.
#![cfg(windows)]
#![allow(dead_code, unreachable_code)]

use metatrader5::client::Client;
use metatrader5::constants::{raw, OrderFilling, OrderType, Timeframe, TradeAction};
use metatrader5::stream::TickStream;
use std::time::Duration;

fn quotes_and_bars() -> Result<(), Box<dyn std::error::Error>> {
    let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
    println!("terminal build {}", mt5.handshake()?);

    let tick = mt5.symbol_info_tick("EURUSD")?;
    println!("{} / {}", tick.bid, tick.ask);

    let now_msc = tick.time_msc;
    let _recent = mt5.copy_ticks_from("EURUSD", now_msc - 60_000, 1000)?;
    let _window = mt5.copy_ticks_range("EURUSD", now_msc - 3_600_000, now_msc)?;

    let bars = mt5.copy_rates_from_pos("EURUSD", Timeframe::H1, 0, 24)?;
    for b in &bars {
        println!("{} o{} h{} l{} c{}", b.time, b.open, b.high, b.low, b.close);
    }
    Ok(())
}

fn streaming() -> Result<(), Box<dyn std::error::Error>> {
    let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
    let start = mt5.symbol_info_tick("EURUSD")?.time_msc;
    let mut stream = TickStream::new(mt5, "EURUSD", start);
    loop {
        for tick in stream.poll()? {
            println!("{} {} / {}", tick.time_msc, tick.bid, tick.ask);
        }
    }
}

fn structures() -> Result<(), Box<dyn std::error::Error>> {
    let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;

    let account = mt5.account_info()?;
    println!(
        "{} {} at 1:{}",
        account.balance, account.currency, account.leverage
    );

    let term = mt5.terminal_info()?;
    println!("build {} connected={}", term.build, term.connected);

    let sym = mt5.symbol_info("EURUSD")?;
    println!(
        "{} digits, point {}, spread {}",
        sym.digits, sym.point, sym.spread
    );
    println!(
        "volume {} to {} step {}",
        sym.volume_min, sym.volume_max, sym.volume_step
    );

    for p in mt5.positions_get()? {
        println!(
            "{} {} @ {} -> {}",
            p.symbol, p.volume, p.price_open, p.profit
        );
    }
    for o in mt5.orders_get()? {
        println!("order {} on {} at {}", o.ticket, o.symbol, o.price_open);
    }

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs() as i64;
    for d in mt5.history_deals(now - 86_400, now)? {
        println!(
            "deal {} {} {} profit {}",
            d.ticket, d.symbol, d.volume, d.profit
        );
    }
    Ok(())
}

fn constants_example() {
    assert_eq!(Timeframe::H1.as_u32(), 16385);
    assert_eq!(Timeframe::from_u32(16385), Some(Timeframe::H1));
    let _ = (TradeAction::Deal, OrderType::Buy, OrderFilling::Fok);
    println!("{}", raw::TRADE_RETCODE_DONE);
}

fn connecting() -> Result<(), Box<dyn std::error::Error>> {
    let timeout = Duration::from_secs(5);
    let _ = Client::connect_auto(timeout)?;
    let _ = Client::connect_to_terminal(r"C:\Program Files\MetaTrader 5\terminal64.exe", timeout)?;
    let _ = Client::launch(r"C:\Program Files\MetaTrader 5\terminal64.exe", timeout)?;
    let _ = Client::connect(r"\\.\pipe\MT5.Terminal.0", timeout)?;
    Ok(())
}

fn counts_calculations_and_history() -> Result<(), Box<dyn std::error::Error>> {
    let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
    mt5.handshake()?;
    let tick = mt5.symbol_info_tick("EURUSD")?;

    let _open = mt5.positions_total()?;
    let _symbols = mt5.symbols_total()?;

    let now = tick.time;
    let month = now - 30 * 24 * 3600;
    let _past_orders = mt5.history_orders_get(month, now)?;
    let _deals = mt5.history_deals(month, now)?;

    let _margin = mt5.order_calc_margin(OrderType::Buy, "EURUSD", 0.10, tick.ask)?;
    let _profit =
        mt5.order_calc_profit(OrderType::Buy, "EURUSD", 0.10, tick.ask, tick.ask + 0.0010)?;
    Ok(())
}

fn market_depth() -> Result<(), Box<dyn std::error::Error>> {
    let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
    mt5.handshake()?;

    let s = mt5.symbol_info("FILUSD")?;
    if s.ticks_bookdepth > 0 {
        mt5.symbol_select("FILUSD", true)?;
        if mt5.market_book_add("FILUSD")? {
            for level in mt5.market_book_get("FILUSD")? {
                println!("{:?} {} x {}", level.book_type, level.price, level.volume);
            }
            mt5.market_book_release("FILUSD")?;
        }
    }
    Ok(())
}
