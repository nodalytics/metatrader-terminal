# metatrader5

```toml
[dependencies]
metatrader5 = "0.1"
```


A Rust client for the MetaTrader 5 terminal. It speaks the terminal's
named-pipe protocol directly: no Python, no `MetaTrader5` package, no NumPy.

## Requirements

- **Rust 1.88 or later**, edition 2021. The floor is `slice::as_chunks`,
  stabilised in 1.88 and used in the record decoders; 1.87 does not compile.
- **Windows**, because the transport is a Windows named pipe. The pipe and
  terminal-discovery modules are `#[cfg(windows)]`, so the crate builds on
  other platforms but cannot connect from them - which is what makes the codec
  and record tests runnable anywhere.
  - **A Wine prefix counts**, and is a case this crate handles deliberately.
    Measured under wine-12.0-rc2 against a live terminal with `mt5-wine-probe`:
    listing the pipe namespace **fails** - `read_dir` on `\\.\pipe\` answers
    `STATUS_BAD_DEVICE_TYPE` - while **process enumeration works**, and so does
    connecting, both by a computed name and with the identity check, which
    needs `OpenProcess`, `GetTokenInformation` and `EqualSid`.

    So `connect_auto` does work in a prefix: it tries the process list first
    and only falls back to the namespace. What is unavailable there is finding
    a terminal running as *another user*, which only the namespace scan can
    see. Build for Windows and run the binary inside the prefix.
- **A running MT5 terminal, logged in.** `connect_auto` finds one that is
  already running; `launch` takes a path and starts one that is not. A terminal
  that is running but not logged in answers the handshake and then refuses the
  calls that need a broker, which reads as a protocol fault but is not one.

```rust
use metatrader5::client::Client;
use metatrader5::constants::Timeframe;
use std::time::Duration;

// Finds the running terminal, on Windows and inside a Wine prefix alike.
let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
println!("terminal build {}", mt5.handshake()?);

let tick = mt5.symbol_info_tick("EURUSD")?;
println!("{} / {}", tick.bid, tick.ask);

let bars = mt5.copy_rates_from_pos("EURUSD", Timeframe::M1, 0, 100)?;
println!("{} bars, last close {}", bars.len(), bars[bars.len() - 1].close);

let account = mt5.account_info()?;
println!("{} {}", account.balance, account.currency);
```

## What it covers

Every call the official Python package exposes, less the three whose job Rust
does another way: `initialize` is `connect_auto`/`launch`, `last_error` is
`Result`, and `shutdown` is `Drop`.

| Area | |
|---|---|
| Quotes and bars | `symbol_info_tick`, `copy_ticks_from`, `copy_ticks_range`, `copy_rates_from_pos`, `copy_rates_from`, `copy_rates_range` |
| Streaming | `TickStream`, which polls and de-duplicates across the millisecond boundary |
| Structures | `account_info`, `terminal_info`, `symbol_info` (96 fields), `symbols_get`, `orders_get`, `positions_get`, `history_deals`, `history_orders_get` |
| Counts | `positions_total`, `orders_total`, `symbols_total`, `history_orders_total`, `history_deals_total` |
| Trading | `order_send`, `order_check`, `order_calc_margin`, `order_calc_profit` |
| Session | `connect_auto`, `connect_to_terminal`, `launch`, `login`, `version`, `symbol_select` |
| Market depth | `market_book_add`, `market_book_release`, `market_book_get` |
| Constants | The terminal's 223 constants, as 8 enums plus `constants::raw` |

## Using it

**Quotes and bars.** Ticks come in milliseconds, which is worth repeating
because seconds are the natural guess and asking from 1970 makes the terminal
stop answering.

```rust
let tick = mt5.symbol_info_tick("EURUSD")?;

let now_msc = tick.time_msc;
let recent = mt5.copy_ticks_from("EURUSD", now_msc - 60_000, 1000)?;
let window = mt5.copy_ticks_range("EURUSD", now_msc - 3_600_000, now_msc)?;

let bars = mt5.copy_rates_from_pos("EURUSD", Timeframe::H1, 0, 24)?;
for b in &bars {
    println!("{} o{} h{} l{} c{}", b.time, b.open, b.high, b.low, b.close);
}
```

**Streaming.** The terminal pushes nothing, so a stream is a poll that
de-duplicates. `TickStream` keeps the ticks already seen at the cursor's
millisecond, so a tick is neither repeated nor skipped when several share one
timestamp.

```rust
use metatrader5::stream::TickStream;

// The cursor is where to resume from, in milliseconds.
let start = mt5.symbol_info_tick("EURUSD")?.time_msc;
let mut stream = TickStream::new(mt5, "EURUSD", start);
loop {
    for tick in stream.poll()? {
        println!("{} {} / {}", tick.time_msc, tick.bid, tick.ask);
    }
}
```

**Structures.**

```rust
let account = mt5.account_info()?;
println!("{} {} at 1:{}", account.balance, account.currency, account.leverage);

let term = mt5.terminal_info()?;
println!("build {} connected={}", term.build, term.connected);

let sym = mt5.symbol_info("EURUSD")?;
println!("{} digits, point {}, spread {}", sym.digits, sym.point, sym.spread);
println!("volume {} to {} step {}", sym.volume_min, sym.volume_max, sym.volume_step);

for p in mt5.positions_get()? {
    println!("{} {} @ {} -> {}", p.symbol, p.volume, p.price_open, p.profit);
}
for o in mt5.orders_get()? {
    println!("order {} on {} at {}", o.ticket, o.symbol, o.price_open);
}

let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)?
    .as_secs() as i64;
for d in mt5.history_deals(now - 86_400, now)? {
    println!("deal {} {} {} profit {}", d.ticket, d.symbol, d.volume, d.profit);
}
```

**Market depth, where there is any.** Most venues publish a book on few symbols
or none, so check before building on it. Where this crate was measured, **35 of
730 symbols served depth - all of them crypto**; every forex, metal, commodity,
index and synthetic symbol refused. `SymbolInfo::ticks_bookdepth` tells you
which in advance: it reads 10 on exactly those 35 and 0 on the other 695.

Three things to know, each of which reads as a bug and is not:

- **Select the symbol first.** A subscription for a symbol that is not in
  Market Watch fails for that reason, not for want of a book.
- **Acceptance carries no payload.** `market_book_add` succeeds with a status
  and nothing else; a refusal is status `0xffff_ffff`, reported here as
  `Ok(false)` rather than an error.
- **An empty book is a status, not an empty array.** `market_book_get` reports
  "no depth right now" as `0xffff_fffe`, which this crate returns as an empty
  `Vec`. Depth is sporadic even on a symbol that serves it, so poll rather than
  concluding from one read.

```rust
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
```

```rust
mt5.symbol_select("EURUSD", true)?;
if mt5.market_book_add("EURUSD")? {
    for level in mt5.market_book_get("EURUSD")? {
        println!("{:?} {} x {}", level.book_type, level.price, level.volume);
    }
    mt5.market_book_release("EURUSD")?;
} else {
    println!("this symbol serves no book here");
}
```

**Constants.** The enums carry values a caller would not guess — `H1` is
`1 | 0x4000`, not 60. Anything without an enum lives in `constants::raw`.

```rust
use metatrader5::constants::{raw, OrderFilling, OrderType, Timeframe, TradeAction};

assert_eq!(Timeframe::H1.as_u32(), 16385);
assert_eq!(Timeframe::from_u32(16385), Some(Timeframe::H1));

let _ = (TradeAction::Deal, OrderType::Buy, OrderFilling::Fok);
println!("{}", raw::TRADE_RETCODE_DONE);
```

## Connecting

```rust
// Find whatever terminal is running.
Client::connect_auto(timeout)?;

// Or name the installation, which works whether or not it is running yet.
Client::connect_to_terminal(r"C:\Program Files\MetaTrader 5\terminal64.exe", timeout)?;
Client::launch(r"C:\Program Files\MetaTrader 5\terminal64.exe", timeout)?;

// Or connect to a pipe name you already hold.
Client::connect(r"\\.\pipe\MT5.Terminal.<64 hex>", timeout)?;
```

A terminal's pipe name is derived from its executable path, so
`connect_to_terminal` needs nothing running to discover and two installations
in different directories never collide. `connect_auto` goes by the process
list; with more than one terminal running it returns `Discovery(n)` and leaves
the choice to the caller.

`launch` is the equivalent of the Python package's `initialize(path=...)`: it
starts the terminal if it is not already up, then connects.

**`login` needs a connection whose server was verified**, which means one made
by `connect_to_terminal` or `launch` with a path you trust. On any other
connection it refuses with `ServerNotVerified` rather than putting a password
on the wire. Note that a login also changes which account the *terminal* is
attached to, affecting every other client of it.

## Two failure modes worth knowing

**A silent terminal.** `WaitNamedPipeW` waits only for a pipe instance to
accept a connection; it says nothing about whether a reply will come. A
terminal with no broker session accepts and then never answers. Every read and
write is bounded by the connect timeout for that reason — in a process that
owns a venue, a silent stall is worse than a crash, because nothing reports it.

**A desynchronised stream.** A reply carries the command id but not the symbol,
so after an error that leaves bytes in the pipe, a second `symbol_info_tick`
can decode the *first* symbol's reply cleanly. Any error that may leave the
stream misaligned poisons the connection; a venue status, whose frame was
fully read, does not. Reconnect after `Poisoned`.

## Concurrency, and why there is nothing to gain from it

One connection is the fastest configuration. Opening more does not raise
throughput, and the extra connections are not refused either. One terminal, one
host, build 6411, calling `symbol_info_tick` in a tight loop for three seconds
per row - your own figures will differ, but the shape held at every count
tried:

| connections | calls/s | errors |
|---|---|---|
| **1** | **99,558** | 0 |
| 2 | 76,092 | 0 |
| 4 | 84,213 | 0 |
| 8 | 81,036 | 0 |

So the terminal serialises the work whatever you do, and a connection pool,
rayon or an async runtime can only add contention to a queue that already
exists. `Client` takes `&mut self` on every call and `PipeTransport` is `Send`:
one worker owning the connection, with callers queueing behind it, is both the
intended shape and the fast one.

Put the figure next to the data rate before optimising anything. One call costs
about 10 microseconds, and quotes arrive 0.8 to 9 times a second - one every
112 ms on the busiest instrument measured, 1,176 ms on a quiet major. The client
is four orders of magnitude faster than the feed it reads, so reaction time is
set by the venue, not by this crate.

## Testing

```
cargo test                  # codec, records and structures; runs anywhere
cargo test -- --ignored     # needs a terminal on this machine
```

Structure tests use synthetic fixtures only: a real response carries an account
number, a server name and a strategy comment, so no captured *structure* bytes
live in this repository. Captured bytes do exist, of records with no string
fields at all - a tick, two bars, a handshake reply - where there is no field
for an account number or a server name to sit in. The live tests serialize themselves with a mutex, because the tests inside one
binary run on parallel threads and the terminal answers them one at a time.

## Timeframes

All 21 of them, including the ones a toolbar leaves out: M1 M2 M3 M4 M5 M6,
M10 M12 M15 M20 M30, H1 H2 H3 H4 H6 H8 H12, D1 W1 MN1. A live terminal answered
on every one, and a sweep either side of them found nothing else that does.

The encoding is positional - minutes are the plain count, hours `16384 + h`,
weeks `32768 + w`, months `49152 + m` - so `D1` is `H24` by that scheme and
carries 16408 rather than a round number. `Timeframe::from_u32` is the safe way
back from a raw value; it answers `None` for the plausible-looking gaps like
H5 (16389) and H7 (16391), which this terminal refuses.

## Reading an error

A refusal names the call and the code, signed and with the protocol's own name
for it:

```text
the terminal refused symbol_select (cmd 171) with -4 (RES_E_NOT_FOUND)
```

That -4 is the answer to a symbol the terminal does not know - a typo, or a
trailing space - and it says so rather than printing 4294967292. The same code
means different things per command, which is why the command is part of the
message and not decoration.

## Surviving a restart

A broken pipe is ordinary over a long session. `reconnect` opens the connection
again and repeats the identity check, so a different process now answering at
the same pipe name is refused exactly as it would be on a first connection:

```rust
if mt5.is_poisoned() && mt5.can_reconnect() {
    mt5.reconnect()?;
}
```

The new connection is a **new session**: a depth subscription does not survive
it, and neither does a `login`. A client wrapped around a transport you opened
yourself answers `Unreconnectable`, because only you know how to rebuild it.

## Forward compatibility

The wire-decoded types and the protocol enums are `#[non_exhaustive]`, so a
terminal build that adds a property or a deal type is a minor release rather
than a breaking one. `DealType` is the reason this is not hypothetical: the
protocol defines dividend, franked-dividend and tax codes that the enum does
not yet name. `TradeRequest` is deliberately left open, because you build it.

## Examples

Each is a binary in `src/bin`, and **every one that can trade is a dry run
until `MT5_LIVE=1`** - the whole path runs and `order_check` stands in for
`order_send`, because an example that trades the moment it is run is a trap.

| binary | what it shows |
|---|---|
| `mt5-probe` | discovery, handshake, and a tick: the shortest path to "it works" |
| `mt5-tick-stream` | `TickStream` against `copy_ticks_range`, proving it misses nothing |
| `mt5-sma-crossover` | the shape of a strategy: history, a signal, an order, repeat |
| `mt5-tick-scalper` | trading from the tick stream, with a cost guard |
| `mt5-scalp-timeframes` | M1 to M5 together, with a cost table per clock |

The last two measure what a round trip costs before they trade, and refuse when
the arithmetic does not work. On the venue they were written against it does
not: a round trip costs **678% to 800% of one tick's move**, and 37% to 114% of
a median bar's range on the clocks a scalp would use. Both numbers are printed,
and both guards are tunable, so you can see your own venue's figures rather than
trusting these.

## Counts, calculations and history

A `*_total` command answers with a single `u32`, where its `*_get` counterpart
answers with every record: 730 symbols is over two megabytes. Ask for the count
when the count is what you need.

```rust
let open = mt5.positions_total()?;
let symbols = mt5.symbols_total()?;

let now = mt5.symbol_info_tick("EURUSD")?.time;
let month = now - 30 * 24 * 3600;
let past_orders = mt5.history_orders_get(month, now)?;
let deals = mt5.history_deals(month, now)?;
```

Margin and profit can be asked for without building a request at all, which is
the cheap way to size a position before deciding on one.

```rust
let margin = mt5.order_calc_margin(OrderType::Buy, "EURUSD", 0.10, tick.ask)?;
let profit = mt5.order_calc_profit(
    OrderType::Buy,
    "EURUSD",
    0.10,
    tick.ask,
    tick.ask + 0.0010,
)?;
```
