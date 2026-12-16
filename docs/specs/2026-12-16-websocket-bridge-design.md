# A WebSocket-first bridge, in Rust

**Status:** design, awaiting approval.

## Intent

**This is a rewrite, not a refactor.** The current bridge has cost us outages
and bad measurements more times than is worth counting: a trailing engine that
overrode strategy exits, a ledger that carried positions the account never held,
and a readiness gate that published a port with nothing behind it. It is being
replaced.

till_infinity trades several venues, and an adapter is the translation layer
between one venue's API and Nautilus — nothing more. The replacement is a single
Rust binary that holds no trading state and makes no trading decision: one
WebSocket carries market data, execution events, execution submission and
history; REST serves health and read-only information.

## Goals

- One socket per client carries data, events, commands and history.
- REST reduced to health and information.
- No trading state and no trading decision inside the bridge.
- A long history backfill never stalls the tick pump.
- A submit's outcome is knowable after a disconnect, without guessing.
- No Python inside Wine.

## Non-goals

- Changing the EA tick feed or its wire format.
- Touching till_infinity strategy code.
- A second terminal instance (rejected: contention is managed, not out-scaled).
- Fixing the container's process model (see **Deferred**).

## Anti-goals

Failure even if every test passes:

- A submit whose outcome is unknown to the client after a reconnect.
- A retry that opens a **second position**, which a hedging account will do.
- Ticks stalling behind a history request.
- A second source of truth about positions anywhere in the bridge.

## Constraints

Measured on the lab, 2026-12-16. The protocol details behind these live in the
research repo's `2026-12-16-mt5-core-pyd-protocol.md`.

- **The terminal is a one-at-a-time resource.** Today's bridge serializes every
  terminal call behind a single lock. This is **not** an async defect — the
  current code already calls through a thread pool and never blocks its event
  loop. The `MetaTrader5` package is one connection answering one call at a
  time, and no amount of async makes it concurrent.
- **MT5 has no push API for a Python client**, and none for any client: the
  package exposes 269 names and not one registers a callback. Pushes come from
  the EA tick feed or from central polling.
- **The account is hedging**: an opposite order opens a position rather than
  closing one, so a blind retry is not idempotent.
- **Readiness must be a fact, not a log line.** `connection.state ==
  "synchronized"` is a fact; a marker file is not.
- Roughly forty REST routes exist today across nine routers.

## Approaches

**Language: Rust.** A wire-format decoder is exactly where buffer bugs live, and
here a crash takes the venue down. `cargo` cross-compiles to
`x86_64-pc-windows-gnu` in one command, and tokio/tungstenite supply the
WebSocket server that is most of the bridge. C++ is the more native fit — the
terminal, MQL5 and `_core.pyd` are all C++ — but maintainability decided it.

The binary is a **Windows** binary either way. It runs natively on a Windows
host, and on Linux it runs inside the *same Wine prefix as the terminal*,
because that is the only place the terminal's IPC is reachable.

**Back end: two routes, one contract.**

1. **MCP (first).** The terminal's own MCP server on `127.0.0.1:22346` already
   exposes the whole trading surface. **Stress-tested 2026-12-16 and it passes**:
   p50 1 ms, p95 1 ms, max 2 ms; 40 concurrent calls across 8 threads with zero
   errors; history identical to `copy_rates_range` bar for bar and digit for
   digit; balance exact. No reverse engineering, no protocol risk.
2. **The named pipe (later).** `_core.pyd` is a named-pipe client and nothing
   more. Speaking `\\.\pipe\MT5.Terminal.*` directly removes Python, the
   `MetaTrader5` package, NumPy and the version coupling entirely, and is the
   part worth publishing. Its wire format is undecoded, and pipe-name discovery
   is an **open problem under Wine** — enumeration returns zero pipes there.

**They are the same bridge.** The WebSocket contract below does not change
between them, so the back end can be swapped without the adapter noticing. That
is the whole reason to start on MCP: it gets the architecture landed and trading
while the pipe is decoded.

## The design

### One socket, four planes

| Plane | Client sends | Server sends |
|---|---|---|
| Subscriptions | `subscribe` / `unsubscribe` | `tick`, `account` |
| Execution events | — | `order_update`, `position_update`, `fill` |
| Commands | `submit`, `modify`, `close` | `ack` (echoing `id`) |
| History | `history`, `cancel` | `history` chunks, `history_end` |

Every frame carries a `type` and a `seq`; every client-initiated frame carries
an `id` the server echoes. Frames keep the existing `source` stamp so an EA-fed
symbol and a polled one are never confused, and a gap in `seq` stays visible
rather than silent.

### Submits must survive a reconnect

The client generates a `client_order_id` per submit. The bridge keeps
`client_order_id -> outcome` in memory for a TTL that outlives a reconnect.

- A submit for an id already completed returns the **recorded outcome** and does
  not touch the terminal.
- On reconnect the client re-sends every submit it never saw acked, with the
  same id, and learns each outcome rather than guessing.
- **The bridge never retries on its own.** Only the client knows whether the
  intent still stands.

Without this, a dropped socket mid-submit is indistinguishable from a rejected
order, and the recovery doubles a position on a hedging account.

### History is chunked because of the lock

```
-> {"action":"history","id":"h1","symbol":"XAUUSD","period":"M15",
    "datetime_from":...,"datetime_to":...,"chunk":500}
<- {"type":"history","id":"h1","seq":0,"bars":[...]}
<- {"type":"history_end","id":"h1","count":5000}
```

Between chunks the worker releases the terminal and yields, so ticks and
commands interleave. `chunk` bounds how long anything else waits, and `cancel`
stops an abandoned backfill.

**Request sizes are bounded by the venue, not by us:** `copy_rates_from_pos`
refuses `count=1000000` with `Invalid params` and accepts `200000`. A chunk size
must stay well inside that, and an over-large ask must not be reported as a
venue failure.

### One worker owns the terminal

All terminal access goes through a single queue with a fixed priority —
**commands, then data polls, then history chunks** — so a submit is never stuck
behind a backfill. This makes the serialization explicit instead of emergent.

### Execution events replace execution polling

The bridge polls positions and account centrally, diffs successive reads, and
emits `order_update`, `position_update` and `fill`. A `seq` gap tells the client
to request a snapshot and resync, which is the only honest recovery when frames
were missed.

### What the rewrite does not carry over

- **The trailing-stop scheduler.** Its own comment records why: it moves the
  same stop as the client's bracket on a different clock and wins because it
  runs last — measured at 97 of 99 round trips closing on the stop and 2 on the
  target, in the 21 days to 2026-12-03.
- **The trades database.** It has already carried positions the account never
  held. Nautilus owns trade state; a translator does not get a second ledger.

### REST keeps health and information

REST survives where request/response is the honest shape — a question with a
stable answer, asked rarely, worth being able to `curl` when things break:

- `GET /health` — process **and terminal connection state**, so the readiness
  gate and the Docker healthcheck read a fact.
- **Terminal information** — build, version, `trade_allowed`, the AutoTrading
  toggle, `last_error`, retcode tables.
- **Account information** — the slow-changing fields; live equity streams.
- **Symbol specifications** — contract size, digits, volume limits, trade modes.
- **Calculators** — margin and profit for a hypothetical order.

These are low-frequency by nature, which matters because they still take the
terminal's single lock.

## Lifecycle: start the terminal from Nautilus

The adapter should own the terminal container the way Nautilus's
`DockerizedIBGateway` owns the IB gateway. The target shape, and why we should
**not** copy IB's log-scraping readiness check, is recorded in till_infinity's
`venues/mt5/todo.md`. The short version: gate on `connection.state`, and carry
`servers.dat`, or a fresh container cannot resolve its broker.

## Publishing

The pipe client is intended for release under `github.com/ojies`. That fixes the
crate's shape now: it must stand alone as an MT5 client, knowing nothing about
till_infinity, its desks or its configuration — the same boundary we want
anyway, enforced by the repository being public.

## Deferred, deliberately

The container runs seven supervised programs; `auto-login` is one-shot and did
not re-run after it exited; and the rpyc option costs three modules. Recorded so
it is not lost, not part of this change.

## Left to the builder

- Exact frame names and a JSON schema per frame.
- Whether REST routes get a deprecation window or go in one step.
- Reconnect and backoff policy on the adapter side.
- How frames map onto Nautilus `OrderFilled` / `PositionChanged` events.
- The TTL for the `client_order_id` map, and whether it survives a restart.
