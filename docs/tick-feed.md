# Why there is no push tick feed

There was one, and it is retired. This records why, because "MT5 has no push
API" invites someone to rediscover the EA route and rebuild it.

## What it was

`symbol_info_tick` is a question, not a subscription, and the Python side has
no callback to register - so `/api/v1/stream` polls. Inside the terminal that
limit does not exist: `OnTick` is a real callback. So an EA,
`MT5/ea/TillTickFeed.mq5`, connected out to a listener in the API and pushed
one line of JSON per tick, and `/stream` preferred it where it was available.

## Why it went

**It was never deployed.** `MQL5/Experts/` in the live prefix held only
`Examples` and `Free Robots`; a search for `TillTickFeed` under the terminal
found nothing. The desk would not have noticed either way - `quote_source`
defaults to `"poll"` and nothing overrode it - so the push path had no
consumer.

**Its real argument has an answer that is not MQL5.** The case for it was never
latency, it was sampling: a poll of `symbol_info_tick` asks about *now*, so a
quote that moved and moved back between two polls never happened as far as the
consumer is concerned, and no interval fixes that. But `copy_ticks_from`
returns the terminal's own recorded ticks from a timestamp. A poller built on
it misses nothing; only delivery latency follows the interval.

**The latency that remains has no payoff.** A round trip costs 678-800% of one
tick's move, so precision below the poll interval buys nothing at any horizon
that survives cost.

**It cost more than it looked.** One chart per symbol to deploy, and a
hand-written socket protocol in the one language in this stack with no test
framework - carrying the live tick feed.

## What replaced it

`/api/v1/stream` polls every followed symbol and stamps `source=poll` on every
frame. `require=ea` is still **refused rather than quietly served**, because a
consumer that asked for a push and got a sample would take every measurement on
a feed that is not the one it thinks it has. The `pushed` key on the `ready`
frame is kept and is always empty, which is the honest answer and needs no
client change.

`/api/v1/stream` now reads `copy_ticks_from` rather than `symbol_info_tick`,
which is the change that actually removes the sampling. Two consequences for a
consumer: a pass emits as many frames as there were ticks rather than at most
one per symbol, and the change filter is gone - the per-symbol cursor makes it
impossible to send a tick twice, which is the job the filter was doing. A
symbol far enough behind to fill one batch gets a `lagging` frame, so falling
behind is reported rather than absorbed.

## What the change is actually worth, measured

Live BTCUSD through the deployed bridge, 2026-12-18 20:57Z: **2,440 recorded
ticks in 300s (8.13/s)**. Replaying a sampler against that record - taking the
latest tick at each sampling instant - gives what `symbol_info_tick` polling
would have caught:

| sampler interval | sees | % of record | missed |
| --- | --- | --- | --- |
| 0.10s | 2,429 | 99.5% | 11 |
| 0.25s | 1,151 | 47.2% | 1,289 |
| 0.50s | 592 | 24.3% | 1,848 |
| 1.00s | 300 | 12.3% | 2,140 |
| 2.00s | 151 | 6.2% | 2,289 |

So at the 0.1s floor a sampler was already nearly complete, and the gap opens
fast below it: a consumer at 0.25s was missing more ticks than it saw. The
point of reading the record is that **completeness no longer depends on the
interval at all** - the interval now buys latency and nothing else.

Two corrections this measurement forced, recorded because the first versions
of this page and of `stream.py` got them wrong:

- **The old change filter was not discarding real ticks.** It keyed on
  `(bid, ask, time_msc)`, and `time_msc` differs between any two distinct
  ticks, so the tuple always differed. It only suppressed re-sends of one
  tick. Removing it is still right, because the cursor does that precisely,
  but "it dropped a second real tick at the same price" was not true.
- **Repeat prices are rare here anyway**: exactly **1** adjacent identical
  `(bid, ask)` pair in 2,440 ticks, 0.04%. The volume-at-a-level argument is
  sound in principle and near-empty on this feed.

A caution for anyone repeating this: `GET /symbols/ticks/{symbol}` takes **no**
`use_cache` parameter, so it serves a 1-second-cached tick and `?use_cache=false`
is silently ignored. Measuring through it reports ~12% - the 1.00s row above -
no matter what interval you poll at. The websocket poller bypassed that cache,
so the REST route is the wrong instrument for this question.
