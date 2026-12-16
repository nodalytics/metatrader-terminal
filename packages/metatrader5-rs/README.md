# metatrader5-rs

A Rust client for the MetaTrader 5 terminal's named-pipe protocol. It talks to
the terminal directly — no Python, no `MetaTrader5` package, no NumPy.

```rust
use metatrader5::client::Client;
use std::time::Duration;

let mut mt5 = Client::connect_auto(Duration::from_secs(5))?;
println!("terminal build {}", mt5.handshake()?);
let tick = mt5.symbol_info_tick("EURUSD")?;
println!("{} / {}", tick.bid, tick.ask);
```

## The protocol

A request is one write:

```
[u32 payload_len][u32 cmd][args...]
```

A response is **two reads**: a 4-byte length, then the frame itself.

```
[u32 cmd][u32 status][payload]
```

`status == 1` means success. Everything is little-endian. A string is
`[u32 char_count][UTF-16LE units]` — a count of code units, not bytes, which
is the kind of detail that only shows up with a non-ASCII symbol name. An
array is `[u32 count][count x fixed-size record]`.

Records are **packed, with no padding**. `MqlTick` places an `f64` at offset
56 immediately after a `u32` at 52, which no natural alignment would do. Both
`MqlTick` and `MqlRates` are 60 bytes; `MqlBookInfo` is 28.

A request with no arguments is **8 bytes**, not 12: the payload is the command
id alone. Nine of the terminal's commands use that shape.

## What is proven, and what is not

Everything here was decoded by watching real traffic at `ntdll!NtWriteFile`
and `NtReadFile` — not from documentation. The tests carry captured frames as
fixtures, so a layout change fails loudly instead of returning plausible
numbers.

| Area | Status |
|---|---|
| Framing, status handling, short reads | Verified against a live terminal, build 6411 |
| `symbol_info_tick`, `copy_rates_from_pos`, `copy_ticks_from` | Verified live |
| Market depth (`market_book_*`) | Command ids and request bytes verified against captured frames. **The `MqlBookInfo` response layout is not validated** — every broker reachable from here refuses the subscription, so no real record has been seen. |
| `order_send` | Not implemented. Its id is probably 161, by inference from the gap between `order_check` (160) and `order_calc_margin` (162), but that is an inference and is labelled as one. |

## Running inside Wine

On Linux the terminal runs under Wine, and that is where this client runs too
— as a Windows binary inside the same prefix, because Wine implements named
pipes internally. The pipe is not a file a Linux process can open.

**`connect_auto` does not work there.** Listing the pipe namespace fails under
Wine with an OS error rather than returning an empty list, so the client
cannot discover the terminal and must be given a name:

```rust
Client::connect(r"\\.\pipe\MT5.Terminal.<64 hex>", timeout)
```

The error distinguishes the two cases: `EnumerationUnavailable` means ask with
a name, `Discovery(0)` means no terminal is running.

The pipe's name is a 64-hex digest **of the terminal's data directory path**.
Proven both ways: the same installation at two paths produced two digests, and
a mutated configuration at one path produced the same digest. It is computed,
not stored, and about 530 hash candidates failed to reproduce it — so it must
be read from the environment, never derived.

## Two failure modes worth knowing

**A silent terminal.** `WaitNamedPipeW` waits only for a pipe instance to
accept a connection; it says nothing about whether a reply will come. A
terminal with no broker session accepts the connection and then never answers.
Every read and write here is bounded by the connect timeout for that reason —
in a process that owns a venue, a silent stall is worse than a crash, because
nothing reports it.

**A desynchronised stream.** A reply carries the command id but not the
symbol, so after an error that leaves bytes in the pipe, a second
`symbol_info_tick` can decode the *first* symbol's reply cleanly. Any error
that may leave the stream misaligned poisons the connection; a venue status,
whose frame was fully read, does not. Reconnect after `Poisoned`.

## Concurrency

The terminal answers one client at a time. `Client` takes `&mut self` on every
call, and `PipeTransport` is `Send`, so the intended shape is one worker that
owns the connection with callers queueing behind it.

## Testing

```
cargo test                     # codec and records, runs anywhere
cargo test -- --ignored        # needs a terminal on this machine
```

The live tests serialize themselves, because the terminal is a one-at-a-time
resource and `cargo test` runs test binaries in parallel.
