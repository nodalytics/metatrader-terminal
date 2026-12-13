# API reference

All endpoints (except auth, health, and docs) require an `X-API-Key` header. Get your key via `POST /api/v1/auth/login`.

### Terminal & Account
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| GET | `/api/v1/terminal/info` | Terminal info (build, connected, trade_allowed) |
| GET | `/api/v1/terminal/account/info` | Account info (balance, equity, margin) |
| GET | `/api/v1/terminal/version` | MT5 version |
| POST | `/api/v1/terminal/disconnect` | Disconnect from terminal |
| GET | `/api/v1/terminal/ping` | Broker ping latency |
| GET | `/api/v1/terminal/algo-trading` | Is AutoTrading on? (`trade_allowed`) |
| POST | `/api/v1/terminal/algo-trading` | Set AutoTrading. Idempotent - `{"enabled": true}` |

#### AutoTrading, and why it needs an endpoint

`MetaTrader5` can read `terminal_info().trade_allowed` and cannot change it: the
Algo Trading switch is a GUI control with no programmatic setter. So this
endpoint sends Ctrl+E over VNC, and everything interesting about it is in the
guard rails:

* **It is a setter, not a toggle.** It reads the current state and presses only
  on a genuine mismatch, so calling it twice is the same as calling it once and
  it is safe in a deploy step. An earlier start-up path pressed Ctrl+E three
  times on an unknown state - an odd number, so it guaranteed a net change from
  wherever it started, which is how AutoTrading came to be *off*.
* **It will not press on an unknown state.** If `terminal_info()` cannot answer,
  that is not "off"; it returns 409 rather than guessing.
* **It verifies against the terminal, not the log.** The terminal's log records
  a *transition*, so it is silent about a terminal that has never toggled - one
  incident had 20,998 log lines with no mention of trading while every order was
  rejected with 10027.

`account.trade_allowed` is a **different** flag, set by the broker. A terminal
can report `True` there and still refuse every order because this one is false.

```bash
curl -X POST localhost:8000/api/v1/terminal/algo-trading \
     -H "X-API-Key: $KEY" -H 'Content-Type: application/json' \
     -d '{"enabled": true}'
# {"trade_allowed": true, "changed": true, "presses": 1}
```

`assets/toggle_algo.py` does the same thing from a shell. It is duplicated
rather than shared on purpose: it is the break-glass path, and it has to work
when this service will not start.

**And the endpoint is the remedy, not the prevention.** The prevention is
`assets/ensure_algo_ini.py`, which `run-mt5.sh` now runs **before every launch**.
`common.ini` holds the persistent form of the switch, and that file was written
only inside the installer's `if [ ! -f terminal64.exe ]` branch - set once, never
reasserted. MT5 rewrites it on exit, so a terminal that ever exited with the
switch off left it off for every launch afterwards, which is exactly the
2026-09-24 outage.

That script is surgical for a reason worth knowing before editing it: a live
`common.ini` is not the four lines the installer wrote. It holds
`[Common] Environment=...`, MT5's **encrypted credential blob**, beside `Login`
and `Server`. Rewriting the file the way the installer does would take the
account's login with it, and the failure would show up as an unrelated inability
to connect. So it changes one value in place, preserves every other line
byte-for-byte, writes atomically via a temporary file in the same directory, and
keeps one backup the first time it changes anything.

The encoding is part of the contract: MT5 writes UTF-16LE with a byte-order mark
and CRLF, and silently ignores a file in any other encoding - a failure that
would look exactly like the script not working while it reported success. It
reads the file back after writing for that reason.

It runs under the container's `python3` (3.9), not Wine's, and is never fatal: a
terminal that starts with AutoTrading off is recoverable through the endpoint
above, and one that does not start is not.

#### `/health` answers three questions, not one

```json
{"status": "ok", "version": "1.0.0", "connected": true,
 "trade_allowed": true, "build": 6182}
```

`status` is about this web service and stays `ok` whenever it can answer, so a
load balancer can keep using it. A caller that needs a **tradable** terminal
must read `connected` and `trade_allowed`, because the two failures that have
actually happened here both left `status` at `ok`: a consumer polled a bridge
with no terminal attached for over a day, and a terminal with AutoTrading off
refused every order while reporting healthy.

`build` is carried because the terminal's build has broken the Python binding's
IPC before, and without it "which build was that on?" is unanswerable after the
fact. It never raises - a health route that 500s when the terminal is missing
tells you less than one that reports the terminal is missing.

### Symbols & Market Data
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| GET | `/api/v1/symbols/` | List all symbols |
| GET | `/api/v1/symbols/{symbol}` | Symbol info |
| POST | `/api/v1/symbols/select/{symbol}` | Add symbol to Market Watch |
| GET | `/api/v1/symbols/ticks/{symbol}` | Current bid/ask tick |
| GET | `/api/v1/symbols/ticks?symbols=A,B,C` | Ticks for many symbols in one call |
| GET | `/api/v1/symbols/rates/from` | OHLC bars from datetime + count |
| GET | `/api/v1/symbols/rates/pos` | OHLC bars from position + count |
| GET | `/api/v1/symbols/rates/range` | OHLC bars for date range |
| GET | `/api/v1/symbols/ticks/{symbol}/from` | Tick data from datetime + count |
| GET | `/api/v1/symbols/ticks/{symbol}/range` | Tick data for date range |
| POST | `/api/v1/symbols/book/{symbol}/subscribe` | Subscribe to Level 2 depth |
| POST | `/api/v1/symbols/book/{symbol}/unsubscribe` | Unsubscribe from depth |
| GET | `/api/v1/symbols/book/{symbol}` | Get current depth snapshot |

> [!WARNING]
> **Do not poll `/symbols/{symbol}` for a quote.** `symbol_info` returns the
> symbol's *specification*, and the `bid`/`ask` on it is a snapshot the terminal
> refreshes on its own terms. Measured 2026-11-04: eight reads three seconds
> apart returned the same bid, the same ask **and the same `time`**, while
> `/symbols/ticks/{symbol}` moved on every one.
>
> A client that polled the specification published **7 quotes from 2,399
> polls** - one per symbol, and then nothing, because its de-duplication was
> correctly suppressing a price that never changed. Nothing raised and nothing
> warned; the feed simply read as a market nobody was quoting.
>
> For a sampled quote use **`/symbols/ticks/{symbol}`** (`symbol_info_tick`,
> the latest tick). For a complete one use the **EA push** below - a poll is a
> sample, and two ticks inside one interval arrive as the later of them.

### Trading
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| POST | `/api/v1/trading/order` | Place market order (BUY/SELL) |
| POST | `/api/v1/trading/modify-sl-tp` | Modify SL/TP on open position |
| GET | `/api/v1/trading/order_check/{symbol}` | Check if symbol is tradeable |

> [!IMPORTANT]
> **`type_filling` is a property of the symbol, not a preference.** Read
> `filling_mode` from the symbol and pick from it: bit 1 is `FOK`, bit 2 `IOC`,
> bit 4 `RETURN`. Every symbol on the Deriv demo account reports
> `filling_mode=1` - **FOK only** - and sending `IOC` returns
> `10030, Unsupported filling mode` on **every** market order. Measured
> 2026-11-04 on EURUSD: `FOK` filled at retcode 10009, `IOC` and `RETURN` were
> both refused.

### Orders (Pending)
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| GET | `/api/v1/orders/` | List pending orders |
| GET | `/api/v1/orders/total` | Count pending orders |
| POST | `/api/v1/orders/pending` | Place pending order (BUY_LIMIT, SELL_STOP, etc.) with optional expiration |
| PUT | `/api/v1/orders/{ticket}` | Modify pending order (price, SL, TP, expiration) |
| DELETE | `/api/v1/orders/{ticket}` | Cancel pending order |
| GET | `/api/v1/orders/calc/margin` | Calculate required margin |
| GET | `/api/v1/orders/calc/profit` | Calculate potential profit/loss |

### Positions
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| GET | `/api/v1/positions/` | List open positions |
| GET | `/api/v1/positions/by_symbol/{symbol}` | Positions by symbol |
| POST | `/api/v1/positions/close` | Close position (full or partial via `volume` param) |
| POST | `/api/v1/positions/close_all` | Close all positions |
| POST | `/api/v1/positions/modify` | Move a stop or target, **by ticket** |

> [!IMPORTANT]
> **`/positions/close` and `/positions/close_all` take query parameters, not a
> JSON body.** They declare `ticket`, `volume` and `type_filling` as plain
> function arguments with no request model, so a body gives
> `422 field required` for `query.ticket`. They are the only write routes shaped
> that way: `/trading/order` takes `MarketOrderRequest`, `/positions/modify`
> takes `ModifySLTPRequest` and `/orders/pending` takes `PendingOrderRequest`.

> [!NOTE]
> `GET /api/v1/positions/?magic=...` filters to positions carrying that magic
> number, which is how a bot finds its own trades and leaves everything else
> alone. A magic of `0` is a real value — it is what a hand-placed trade
> carries — and is filtered for, not treated as "no filter".
>
> `POST /positions/modify` takes the MT5 ticket. The older
> `/trading/modify-sl-tp` takes a `trade_id` from this service's own database
> and so cannot touch a position it did not record; it remains for callers
> already using it.

### Streaming

| Protocol | Endpoint | Description |
| :--- | :--- | :--- |
| WS | `/api/v1/stream` | Quotes, positions and account, pushed as they change |

**The URL depends on how you are reaching the terminal**, and the three forms
are not interchangeable:

| From | URL |
| :--- | :--- |
| the same host | `ws://localhost:8000/api/v1/stream` |
| through the Nginx proxy | `wss://mt5-api.yourdomain/api/v1/stream` |
| a remote box over the reverse tunnel | `ws://host.docker.internal:8000/api/v1/stream` |

The proxy form is `wss://`, not `ws://` — `snippets/proxy_params.conf` already
carries the `Upgrade` and `Connection` headers the handshake needs, so the
socket works over TLS with no extra configuration. The tunnel form is the one a
trading service on another instance uses; nothing on that instance listens on
8000, and [Remote access](remote-access.md)
explains why it still resolves.

Query parameters, all optional except the key: `api_key`, `symbols` (comma
separated), `magic` to filter positions to one bot's trades, and `interval` for
the quote loop in seconds.

```bash
wscat -c "ws://localhost:8000/api/v1/stream?api_key=KEY&symbols=XAUUSD,BTCUSD&magic=777701"
```

```jsonc
<- {"type": "ready",  "symbols": ["BTCUSD", "XAUUSD"], "interval": 0.25}
<- {"type": "tick",   "symbol": "XAUUSD", "bid": 4400.0, "ask": 4400.5, ...}
<- {"type": "positions", "positions": [ ... ]}
<- {"type": "account",   "equity": 10002.5, "balance": 10000.0, ...}

-> {"action": "subscribe",   "symbols": ["EURUSD"]}
-> {"action": "unsubscribe", "symbols": ["BTCUSD"]}
-> {"action": "ping"}
```

**Why it exists.** REST is the wrong shape for a price feed: a client learns
things at the rate it asks rather than the rate they change, is blind between
polls, and spends most round trips discovering nothing has moved.

MT5 has no push API — `symbol_info_tick` is a question, not a subscription — so
this still polls. What changes is that *one* loop inside the process already
holding the terminal connection does it, and **only differences are sent**. A
quiet symbol costs nothing; a busy one arrives as fast as it moves. Positions
and the account are polled on a slower loop and sent when the set changes,
which is what makes a server-side stop-out visible: it produces no message
anywhere, the position simply stops being there.

Floating profit is deliberately excluded from the change comparison. It moves
on every tick, and including it would turn the slow loop into a second quote
feed.

Authentication takes the same key as the REST routes, from the `X-API-Key`
header or the `api_key` query parameter — the query form because browsers
cannot set headers on a WebSocket handshake.

### History
| Method | Endpoint | Description |
| :--- | :--- | :--- |
| GET | `/api/v1/history/deals` | Trade deal history |
| GET | `/api/v1/history/orders` | Order history |
| GET | `/api/v1/history/order_by_ticket/{ticket}` | Single order by ticket |

> [!IMPORTANT]
> **These routes spell the range `from_date` / `to_date`**, while
> `/symbols/ticks/{symbol}/range` and `/symbols/rates/from` spell it
> `date_from` / `date_to`. FastAPI drops an unrecognised query parameter
> silently and `HistoryService` then substitutes **`now - 30 days`**, so a
> client using the symbol spelling asked for one hour and received a month,
> with a `200` and nothing to indicate the window had been ignored. Measured
> 2026-11-04: 0 deals for the correct spelling against **4,013** for the wrong
> one.
>
> Both spellings are now accepted and an explicit `from_date` wins. An omitted
> range is **30 days**, not all history, and the 30-day payload on
> `/history/orders` is about 1MB and has come back unparseable once.

> [!TIP]
> Full interactive docs with request/response schemas are available at `/docs` (Swagger UI) once the API is running.

---

[← back to the README](../README.md)
