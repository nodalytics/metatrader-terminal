# Pushing ticks instead of asking for them

`/api/v1/stream` polled for everything, and said so in its own docstring: "MT5
has no push API, so this polls." That is true of the **Python** side -
`symbol_info_tick` is a question and there is no callback to register - and it
is not true inside the terminal, where `OnTick` is a real callback.

So the push starts there. `MT5/ea/TillTickFeed.mq5` connects out to a listener
in this container and sends one line of JSON per tick; `/api/v1/stream` relays
those frames to its consumers and keeps polling for every symbol no EA is
feeding.

**Why this matters more than latency.** A poll is a sample: a quote that moved
and moved back between two polls never happened as far as a consumer is
concerned, and a tighter interval still samples - it just costs the terminal
more. A push carries every tick the terminal saw, and the EA's `seq` counter
makes a *lost* frame visible, so a consumer can refill the window from
`copy_ticks_range` instead of silently having a hole.

### Setting it up

1. Open MetaEditor in the container's VNC session, compile
   `MT5/ea/TillTickFeed.mq5`.
2. Tools → Options → Expert Advisors → allow `127.0.0.1`. MT5 checks that
   allow-list for `SocketConnect`, not only for `WebRequest`, and a missing
   entry is the usual reason the EA logs "cannot reach".
3. Attach it to **one chart per symbol**. `OnTick` only fires for the chart's
   own symbol, and the alternative - one EA calling `SymbolInfoTick` for others
   on a timer - is polling again with extra steps.

### Checking it

**Three things can silently not be true** and they look identical from a
consumer's side: the EA may not be compiled, the chart may not be open, or
`127.0.0.1` may not be in Tools -> Options -> Expert Advisors - which MT5
checks for `SocketConnect`, not only for `WebRequest`. In every case a symbol
is quietly polled instead of pushed.

```bash
curl -s localhost:8000/feed
# {"enabled":true,"listening":"127.0.0.1:18823","received":48213,
#  "gaps":0,"dropped":0,"subscribers":1,"symbols":["EURUSD","XAUUSD"]}
```

`symbols` is the answer: a name appears there only once a frame has actually
arrived for it, and leaves after two minutes of silence. An empty list with
`enabled: true` means nothing connected. `gaps` is the question after that -
frames the EA stamped that did not arrive, each one a tick a consumer has to
refill from `copy_ticks_range`.

Unprotected, like `/health` and for the same reason: a probe should not need a
credential to say whether the thing is working, and it carries no account
information.

### Reading it

Every frame carries `source`, `ea` or `poll`, so a consumer never has to infer
which feed it is on. A client that must have the push asks for it:

```
ws://host:8000/api/v1/stream?symbols=EURUSD&require=ea
```

and is **refused**, naming the symbols that are missing, rather than quietly
polled. A consumer that asked for a push and silently got a sample would take
every measurement on a feed that is not the one it believes it has, and nothing
about the result would look wrong.

`flags` and `time_msc` are passed through untouched **on the push path**. MT5's
tick flags carry an undocumented bit 128, so a one-sided revision is
`flags in (4, 130)` and never `flags in (2, 4)`; and `time_msc` is broker
server time, which is not UTC on any broker - both are the consumer's to
interpret, where it can be tested.

**The polled routes are not untouched, and the difference has cost a desk every
bar it should have received.** `/symbols/rates/*` and `/symbols/ticks/*` build a
DataFrame and run `pd.to_datetime` over `time` (and `time_msc` on ticks) before
`to_dict`, so those fields serialise as **ISO strings** - `"2026-11-03T20:15:00"`
- where the EA push sends the terminal's integer. A client that assumes MT5's
native epoch, as one reasonably would from the paragraph above, raises
`invalid literal for int() with base 10: '2026-11-...'` on every poll. It stays
connected and healthy while doing it, so the symptom is a consumer that has
quotes and no bars.

The string is naive and is UTC, because pandas produced it from an epoch. A
consumer should accept an integer, a float and an ISO string on these fields
rather than branch on the route it called.

Returning epochs everywhere would be the cleaner API and is **not** done here:
it would break any client already parsing the strings. Documented instead, so
the choice is visible.
`last`, `volume` and `volume_real` are sent and are useless on this feed, an
MT5 tick being a quote update: they read 0 or a constant 5000, and they are
included so a consumer can confirm that rather than take it on trust.

---

[← back to the README](../README.md)
