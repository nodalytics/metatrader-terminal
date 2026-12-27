# Rust bridge design

**Status:** proposed, 2026-12-18
**Supersedes the transport half of:** `2026-12-16-websocket-bridge-design.md`

## Intent

Replace the bridge's implementation with the published `metatrader5` crate,
keeping its REST contract, so that **Windows Python leaves the Wine prefix**.

The bridge today is `C:\Python\python.exe -m app`: a FastAPI service running on
Windows Python *inside* the terminal's Wine prefix, because the `MetaTrader5`
package is the only way it could reach the terminal. That is the root of the
failure mode this repository keeps paying for - a terminal self-update or an
unpinned installer breaks a Python environment that must live beside the
terminal, and the desk goes down with it.

The crate removes the reason that Python is there. It speaks the named-pipe
protocol directly, and as of 2026-12-18 that is measured, not assumed: a
`windows-gnu` build run under `wine-12.0-rc2` inside the live
`mt5-terminal` container connected to the running terminal, confirmed its
identity, and read a tick. The identity check is the part that matters, because
it calls `OpenProcess`, `GetTokenInformation` and `EqualSid`; had Wine faked
those, `login` could never be trusted there and this design would be dead.

## Goals

- The REST contract does not change. `till_infinity`, `packages/nautilus-mt5`
  and `packages/mcp-server` are unmodified by this work.
- No Python inside the Wine prefix.
- The existing endpoint tests pass unchanged against the new implementation.
- Fewer moving parts in the prefix: one static binary, no pip, no
  site-packages, nothing to reinstall after a terminal update.

## Non-goals

- Changing what the desk trades, how it sizes, or any strategy behaviour.
- Getting *out* of Wine. The pipe is a Windows object and lives in the prefix;
  the binary still runs there. This removes Python from the prefix, not Wine.
- Replacing the REST surface with something better. A nicer interface is a
  separate argument, and bundling it would mean changing three consumers while
  also changing the transport, so that neither change could be judged.
- Rewriting `till_infinity`'s venue layer. That is approach B below, rejected.

## Anti-goals

Things that would make this a failure even if it shipped:

- **The desk cannot trade during the switch.** The REST contract is the seam
  precisely so the old service can be put back by changing one image tag.
- **Orders move into MQL5.** Settled previously and not reopened: execution in
  the least testable language in the stack.
- **A behaviour change hidden inside a "port".** Any endpoint whose response
  changes shape is a deliberate, separately-argued decision, not a side effect.

## Constraints

- **24 of 24** MT5 protocol calls the bridge makes are already in the crate,
  with no gaps; `initialize`, `shutdown` and `last_error` are the Python
  package's lifecycle and are replaced by construction. The crate carries seven
  commands the bridge does not use. **The protocol layer is not a risk.**
- **AutoTrading cannot be ported.** `services/algo.py` moves the toggle with a
  synthetic VNC keypress, because MetaQuotes ships `trade_allowed` as readable
  and deliberately offers no setter - the switch exists so a human decides a
  robot may trade. No pipe command can do this, in any language.
- **The terminal serialises.** Measured: 1 connection 99,558 calls/s, 8
  connections no faster. A connection pool buys nothing and adds contention.
- **The prefix cannot list the pipe namespace** (`STATUS_BAD_DEVICE_TYPE`), so
  a terminal owned by another user is unreachable there. Process enumeration
  works, so `connect_auto` is fine for the terminal the service runs beside.
- The crate is Windows-only for transport and pinned to Rust 1.88.
- The live desk runs this code now. `python-bridge` is the maintenance branch
  and `pre-rust-bridge` tags the last Python-only commit.

## Approaches considered

**A - Reimplement the bridge internals in Rust, keep the REST surface.**
Chosen. The REST contract is an existing, tested seam; the ~40 endpoints have
test files (`test_trading.py`, `test_positions.py`, `test_feed.py`, …) that
become a conformance suite, so the work is a refactor against a spec that
already exists. Consumers are untouched and rollback is an image tag.

**B - PyO3 bindings, desk imports the crate directly.** Rejected. It deletes
the REST hop, but rewrites `till_infinity/venues/mt5`, orphans `nautilus-mt5`
and `mcp-server`, and - fatally - would put the desk process inside the Wine
prefix, which is worse than what exists.

**C - Retire the EA only, leave the bridge alone.** Not rejected: adopted as
phase 1 of A. It is nearly free and removes the least testable component.

## Design

Target shape:

```
consumers ──REST :8000/api/v1──► [wine prefix: mt5-bridge (Rust) ──pipe──► terminal]
                                 [          : vnc sidecar for AutoTrading     ]
```

### What is deleted outright

- **The rpyc remote-terminal option**, 662 LOC: `terminal_transport.py` (189),
  `terminal_server.py` (318), `terminal_wire.py` (155). It exists so the API
  can run off-host from the terminal. The Rust binary serves HTTP from inside
  the prefix itself, so the split it was built to allow no longer has a
  purpose, and a second wire format with its own value encoding goes with it.
- **`TillTickFeed.mq5`** and its listener. See phase 1.
- **`initialize` / `shutdown` / `last_error` plumbing.** The crate returns
  errors directly, named and signed, rather than requiring a second call to ask
  what went wrong.

### What stays, and where

| Concern | Today | After |
|---|---|---|
| Protocol calls | `MetaTrader5` pkg | the crate |
| REST routing, models | FastAPI, 1,433 LOC | Rust HTTP, same paths and shapes |
| `sent.py` order-reply reading (122) | Python | Rust - it is protocol semantics |
| `trailing.py` (54) | Python | Rust, stateful in-process |
| `cache.py` (39) | Python | Rust |
| API-key auth (40) | `APIKeyHeader` | same header, same env var |
| `db/` + `models/` (97+) | SQLite via SQLAlchemy | **decide in phase 2** |
| `algo.py` AutoTrading (209) | VNC keypress | **unchanged, sidecar** |

`algo.py` is the one piece that does not move. It keeps its own small Python
service with `vncdotool`, outside the prefix, and the Rust bridge proxies
`/algo-trading` to it. Keeping the VNC stack is already a settled decision - it
is the GUI when things break - so this adds no dependency that was not there.

### Phases

Each phase ships on its own and leaves the desk working.

1. **Retire the EA.** Measured as free, not argued as cheap. **The EA is not
   deployed**: `MQL5/Experts/` in the live prefix holds only `Examples` and
   `Free Robots`, and a `find` for `TillTickFeed` anywhere under the terminal
   returns nothing. Nothing is running it, so nothing loses it.

   Nor would the desk notice if it were. `till_infinity`'s
   `venues/mt5/config.py` declares `quote_source: str = "poll"` and neither the
   compose file nor the environment overrides it, so the desk polls and has
   never consumed the push feed.

   `stream.py` also already ships both sources and polls any symbol without an
   EA, so the fallback is not new code - it is the path every symbol currently
   takes.

   The EA's real argument is not latency, it is sampling - `stream.py` says it
   plainly: a quote that moved and moved back between two polls never happened
   as far as the consumer is concerned. That is true of the current poller,
   which calls `symbol_info_tick`, a question about *now*. It is **not** true of
   `copy_ticks_from`, which returns the terminal's own recorded tick history
   from a timestamp. Polling that is not sampling: no tick is missed, and only
   delivery latency follows the poll interval.

   So the change is poller-to-poller, `symbol_info_tick` to `copy_ticks_from`,
   which answers the completeness objection without MQL5. The residual loss is
   latency alone, and a round trip costs 678-800% of one tick's move, so it has
   no payoff at any horizon that survives cost. Deletes 231 lines of MQL5, the
   chart-per-symbol deployment, and `feed.py`'s socket listener.
2. **Decide the database.** Before any porting. Establish what actually reads
   those tables; if the answer is nothing, it is deletion, not migration. This
   is a question, not a task, and it gates how much of phase 3 exists.
3. **Port the read endpoints.** Account, symbols, rates, ticks, book, history,
   positions, orders. All pure protocol, all covered by the crate, all with
   existing tests. No trading risk.
4. **Port the write endpoints.** Order send, check, modify, close, close-all,
   calc. Behind the same API key. Validated against a demo account before the
   image changes anywhere near production.
5. **Switch the image.** Rust binary replaces Windows Python in the prefix.
   Rollback is the previous tag. The prefix's Python is 398 MB and the base it
   is installed with costs eight times that, so this phase is worth more than
   the interpreter it removes - sized, with the measurements, in
   `2026-12-19-slim-runtime-image.md`.

### Verification

- The endpoint tests are the contract. A port is done when they pass unchanged,
  not when the code looks equivalent.
- `mt5-wine-probe` re-run in the prefix after any Wine or terminal change.
- Phase 4 proves itself against a demo account on the Windows guest, which has
  a logged-in terminal, before anything is deployed.
- A response-shape diff between old and new, per endpoint, recorded in the PR
  that ports it. "Same shape" is a claim that needs evidence.

## Left to the builder

- The Rust HTTP framework. Nothing in this design depends on the choice;
  whatever is smallest and has no async runtime surprises beside a serialising
  pipe client is fine.
- How `trailing.py`'s state is held. In-process is adequate - the terminal is
  the source of truth for positions and the bridge is already a single process.
- Error-to-HTTP-status mapping, as long as it is one table in one place rather
  than per-endpoint.
- Whether the sidecar and bridge share the image or are two containers.

## A finding this surfaced, which is not part of the rewrite

The desk runs `quote_source='poll'`, documented as *"the latest tick, sampled
every `poll_seconds`"*. The mode beside it, `quote_source='ticks'`, is
documented as *"complete, up to one interval late"* - the same history-backed
read this design proposes for the websocket - and it is implemented and tested
(`test_mt5_clients.py`).

So the desk is **sampling quotes while a complete mode sits unused**, and by
`stream.py`'s own argument a quote that moved and moved back between two polls
never happened as far as the desk is concerned. That is a data-quality question
independent of this rewrite, it costs a config change rather than code, and it
should be decided on its own evidence rather than smuggled in here. Flagged,
not actioned.

## Open questions for the operator

- **The database**: what reads it? Phase 2 cannot start without this.
- **Should `/algo-trading` keep its path** when it is served by a sidecar, or
  move to a clearly separate namespace so the one GUI-driven endpoint is not
  mistaken for a protocol call?
- **The `source` field on every websocket frame** is part of the wire contract,
  and `source=ea` stops occurring when the EA goes. A consumer that *requests*
  that source needs an answer: refuse the subscription, or serve `poll` and let
  the field say so. The second keeps old clients working and is honest, since
  the field already tells them which they got - but it is a contract decision,
  not an implementation detail, and `till_infinity` should be checked for
  whether it asks.
