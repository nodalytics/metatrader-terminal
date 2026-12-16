# metatrader5-rs

A Rust client for the MetaTrader 5 terminal. It speaks the terminal's
named-pipe protocol directly — no Python, no `MetaTrader5` package, no NumPy.

```rust
use metatrader5::client::Client;
use std::time::Duration;

// Finds the running terminal, on Windows and inside a Wine prefix alike.
let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
println!("terminal build {}", mt5.handshake()?);

let tick = mt5.symbol_info_tick("EURUSD")?;
println!("{} / {}", tick.bid, tick.ask);

let account = mt5.account_info()?;
println!("{} {}", account.balance, account.currency);
```

The wire format is documented with the rest of the protocol work, in
`research/specs/2026-12-16-mt5-core-pyd-protocol.md` of the research
repository, not here.

## What it covers

| Area | |
|---|---|
| Quotes and bars | `symbol_info_tick`, `copy_ticks_from`, `copy_ticks_range`, `copy_rates_from_pos` |
| Streaming | `TickStream`, which polls and de-duplicates across the millisecond boundary |
| Structures | `account_info`, `terminal_info`, `symbol_info` (96 fields), `orders_get`, `positions_get`, `history_deals` |
| Session | `connect_auto`, `connect_to_terminal`, `launch` (the equivalent of `initialize(path=...)`), `login` |
| Market depth | `market_book_add`, `market_book_release`, `market_book_get` |
| Constants | The terminal's 223 constants, as 8 enums plus `constants::raw` |

## Finding the terminal

The terminal names its pipe after a digest of its own executable path:

```
MT5.Terminal. + UPPER(SHA256(UTF-16LE(lower("\\?\" + path to terminal64.exe))))
```

So a name can be computed rather than discovered, which is what makes this
work under Wine. Three entry points:

- `connect_auto` — enumerates **processes** and derives each terminal's pipe.
  Several terminals in different directories resolve to distinct pipes; more
  than one running yields `Discovery(n)` so the caller chooses.
- `connect_to_terminal(exe_path)` — derives the name from a path directly.
- `launch(exe_path)` — spawns the terminal if it is not running, then connects.

`connect(name)` remains for a name you already hold.

## Wine

Everything above works inside a Wine prefix, with one exception: **the pipe
namespace cannot be listed there at all**. `NtOpenFile` on `\??\pipe\`
succeeds and `NtQueryDirectoryFile` returns `STATUS_BAD_DEVICE_TYPE`, so the
failure is below Win32 and no shim reaches it. Process enumeration does work,
which is why discovery goes that way round.

This is a Windows binary running inside the prefix, not a Linux binary. Wine
implements named pipes internally, so a native Linux process has no path to
one.

## Sending credentials

`login` puts a password on the wire, and the pipe name is derived by a rule
that is published — so another local process could create that name first and
collect whatever is sent. Connecting by path therefore **verifies the server's
identity** (`GetNamedPipeServerProcessId`, then a comparison of the serving
process's own image path), and `login` refuses with `ServerNotVerified` on a
connection where that check never ran.

`login` also changes which account the *terminal* is attached to, affecting
every other client of it. Its argument shape comes from a captured frame and
is deliberately not exercised against a live terminal: a login displaces
whatever session that terminal holds.

## What is proven, and what is not

Everything was decoded by watching real traffic at `ntdll!NtWriteFile` and
`NtReadFile`, and each structure layout by aligning a captured response
against the values the Python package parsed from those same bytes.

| Area | Status |
|---|---|
| Framing, status handling, short reads | Verified live, build 6411 |
| Quotes, bars, ticks | Verified live |
| `AccountInfo`, `TerminalInfo`, `SymbolInfo`, `TradeOrder`, `TradePosition`, `TradeDeal` | Verified live. The strongest checks are internal identities: `equity == balance + profit`, and `(ask - bid) / point == spread` |
| Pipe-name derivation | Reproduces a live terminal's digest; exercised on Windows and under Wine |
| Market depth | Request bytes verified against captured frames. **The `MqlBookInfo` response layout is not validated** — every venue reachable from here refuses the subscription, so no real record has been seen |
| `login` | Implemented from a captured frame, **not exercised live** |
| `order_send` | Not implemented. Its id is 161, confirmed by capture |

Fields that were zero or empty in every capture are placed by packing rather
than confirmed by value — `commission`, `fee` and `external_id` among them.
One is unresolved and says so in the code: a position record carries an extra
8-byte numeric slot the package does not expose, so which of two offsets is
`swap` is undecided.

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

Structure tests use **synthetic fixtures only**: a real response carries an
account number, a server name and a strategy comment, so no captured bytes
live in this repository. The live tests serialize themselves, because the
terminal is a one-at-a-time resource and `cargo test` runs binaries in
parallel.
