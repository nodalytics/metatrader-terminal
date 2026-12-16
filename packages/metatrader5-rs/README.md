# metatrader5-rs

A Rust client for the MetaTrader 5 terminal. It speaks the terminal's
named-pipe protocol directly — no Python, no `MetaTrader5` package, no NumPy.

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

The protocol itself, how it was decoded, and the evidence for what is proven
are documented in `research/specs/2026-12-16-mt5-core-pyd-protocol.md` of the
research repository, not here.

## What it covers

| Area | |
|---|---|
| Quotes and bars | `symbol_info_tick`, `copy_ticks_from`, `copy_ticks_range`, `copy_rates_from_pos` |
| Streaming | `TickStream`, which polls and de-duplicates across the millisecond boundary |
| Structures | `account_info`, `terminal_info`, `symbol_info` (96 fields), `orders_get`, `positions_get`, `history_deals` |
| Session | `connect_auto`, `connect_to_terminal`, `launch`, `login` |
| Market depth | `market_book_add`, `market_book_release`, `market_book_get` |
| Constants | The terminal's 223 constants, as 8 enums plus `constants::raw` |

## Connecting

```rust
// Find whatever terminal is running.
Client::connect_auto(timeout)?;

// Or name the installation, which works whether or not it is running yet.
Client::connect_to_terminal(r"C:\Metatrader-5\terminal64.exe", timeout)?;
Client::launch(r"C:\Metatrader-5\terminal64.exe", timeout)?;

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

## Concurrency

The terminal answers one client at a time. `Client` takes `&mut self` on every
call and `PipeTransport` is `Send`, so the intended shape is one worker owning
the connection with callers queueing behind it.

## Testing

```
cargo test                  # codec, records and structures; runs anywhere
cargo test -- --ignored     # needs a terminal on this machine
```

Structure tests use synthetic fixtures only: a real response carries an account
number, a server name and a strategy comment, so no captured bytes live in this
repository. The live tests serialize themselves, because the terminal is a
one-at-a-time resource and `cargo test` runs binaries in parallel.
