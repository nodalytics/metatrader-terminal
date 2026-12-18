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
one per symbol, and there is no change filter, because an identical quote at a
later timestamp is a second real tick. A symbol far enough behind to fill one
batch gets a `lagging` frame, so falling behind is reported rather than
absorbed.
