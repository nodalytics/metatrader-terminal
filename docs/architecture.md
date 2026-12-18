# Architecture

One container, seven processes, and a Windows application at the bottom of it.
Everything here follows from a single constraint: **the `MetaTrader5` Python
package is win32-only and talks to a terminal on the same machine**. That is
why there is Wine, why the API is Windows Python, and why a GUI stack ships in
a server image.

## The one constraint

`mt5.initialize()` attaches to a *local* terminal over a named pipe. There is
no network protocol to speak instead, and no Linux build of the package. So
the API has to run inside the same Wine prefix as the terminal, as Windows
Python:

```
run-server.sh  ->  wine python -m app          # Windows Python 3.13, not /usr/bin/python3
run-mt5.sh     ->  wine terminal64.exe /portable
```

Both are Wine processes in `/opt/wineprefix`. This is the fact behind most of
the operational surprises: `wineserver -w` waits for *every* Wine process, so
anything that waits for the prefix to go quiet also waits for the API.

## What runs in the container

```mermaid
graph TB
    subgraph host["Docker host"]
        subgraph c["mt5-terminal container"]
            sup["supervisord"]

            subgraph gui["GUI stack - how you get a screen when it breaks"]
                x11["x11<br/>xtigervnc :0"]
                ob["openbox"]
                nv["easy-novnc<br/>:8080"]
                ng["nginx<br/>:6901"]
            end

            subgraph wine["Wine prefix /opt/wineprefix"]
                term["terminal64.exe<br/>/portable"]
                api["server<br/>wine python -m app<br/>:8000"]
            end

            mt5sh["mt5<br/>run-mt5.sh<br/>install + launch loop + pin"]
            al["auto-login<br/>auto_login_wrapper.sh<br/>confirms login over IPC"]
        end

        vol[("mt5-wineprefix<br/>named volume")]
    end

    broker["Broker<br/>MT5 server"]

    sup --> ng & x11 & nv & ob & mt5sh & al & api
    ng -->|proxy| nv
    nv -->|vnc| x11
    mt5sh -->|launches with /config: login ini| term
    al -->|IPC: connected, trade_allowed| term
    api <-->|named pipe, in-process| term
    term <-->|MT5 protocol| broker
    wine --- vol

    style broker fill:#2d3748,color:#fff
    style vol fill:#1a365d,color:#fff
```

Only two ports are published, **both on loopback**:

| Port | Serves | Auth |
| --- | --- | --- |
| `127.0.0.1:8000` | the REST API | `X-API-Key`, except `/health` |
| `127.0.0.1:6901` | noVNC, through nginx | none (basic auth is commented out in `nginx.conf`) |

Reaching either from elsewhere means an SSH tunnel — see `scripts/`.

Inside the container, as measured on the live one 2026-12-13: `6901` nginx,
`8000` the API, `5900` TigerVNC, `6000` the X display and `127.0.0.1:8080`
easy-novnc behind nginx. `127.0.0.1:18823` was the EA tick feed and is now
unused; nothing listens on `18812` either.

## A request's path

```mermaid
sequenceDiagram
    participant cl as Client<br/>(adapter / MCP)
    participant api as FastAPI<br/>/api/v1
    participant svc as service layer
    participant tr as terminal_transport
    participant mt as terminal64.exe
    participant br as Broker

    cl->>api: POST /api/v1/orders  (X-API-Key)
    api->>api: verify_api_key
    api->>svc: trade.send_order(...)
    svc->>tr: mt5.order_send(request)
    Note over tr: inprocess by default:<br/>a direct call, microseconds
    tr->>mt: named pipe
    mt->>br: order
    br-->>mt: retcode + deal
    mt-->>tr: result struct
    tr-->>svc: tagged primitive tree
    svc-->>api: typed model
    api-->>cl: JSON
```

`/health` is the exception and deliberately so: it calls `terminal_info()` and
takes no key, because the one moment you need to read it is when the binding
is broken and nothing else answers.

## The transport has two modes

```mermaid
graph LR
    subgraph ip["inprocess - the default"]
        a1["app"] -->|import MetaTrader5| t1["terminal, same container"]
    end

    subgraph rp["rpyc - optional"]
        a2["app, anywhere<br/>incl. Linux"] -->|tagged primitive trees| ts["terminal_server.py<br/>3 methods"]
        ts --> t2["terminal, in Wine"]
    end

    style ip fill:#1a365d,color:#fff
    style rp fill:#2d3748,color:#fff
```

`rpyc` is **not** an optimisation — it adds a hop that `inprocess` does not
have. What it buys is *where the API may run*: outside the Wine container, or
one API against several terminals, which a win32-only import makes impossible.

**Nothing runs the rpyc side in this deployment.** Verified on the live
container 2026-12-13: no `terminal_server` process, and nothing bound to
`SERVER_PORT` (18812) — that `ENV` default is inert unless you start the
terminal side deliberately. The shipped path is in-process, always.

Nothing crosses as a reference in either direction. `terminal_server.py`
exposes three methods and both directions carry the tagged primitive trees of
`terminal_wire.py`, so neither end ever reads an attribute of an object owned
by the other. That is structural, not a policy setting.

## Market data arrives one way

```mermaid
graph TB
    br["Broker ticks"]
    term["terminal64.exe"]
    br --> term

    term -->|"copy_rates_* / symbol_info_tick"| poll["API request path"]
    poll --> cons["consumers"]

    style br fill:#2d3748,color:#fff
```

It used to arrive two ways: an EA pushed on `OnTick` into a socket listener,
because a poll of `symbol_info_tick` is a *sample* and **a quote that moved and
moved back between two polls never happened** as far as a poller is concerned.

That EA is retired. It was never deployed to the live terminal, nothing
consumed it, and the completeness argument has an answer that is not MQL5:
`copy_ticks_from` returns the terminal's own recorded ticks from a timestamp,
so a poller built on it misses nothing and only delivery latency follows the
interval. [tick-feed.md](tick-feed.md) is the full record, kept so the EA route
is not rediscovered and rebuilt.

Worth keeping in view: it took one chart per symbol to deploy, a hand-written
socket protocol in the one language here with no test framework, and three
independent silent failure modes - uncompiled, chart closed, or `127.0.0.1`
missing from **Tools -> Options -> Expert Advisors**, which MT5 checks for
`SocketConnect` and not only for `WebRequest`. None was visible from outside
the container.

## The launcher, and why it keeps a copy of the terminal

`LiveUpdateMode=2` does not hold. MetaTrader has replaced its own
`terminal64.exe` twice, and one of those builds broke the Python binding's IPC
while the GUI kept running — three days lost in September 2026, five in
December. There is also no versioned installer to pin to: MetaQuotes publishes
only *latest*.

So the defence is to keep a copy of a terminal that **demonstrably answered**:

```mermaid
stateDiagram-v2
    [*] --> install: no terminal64.exe<br/>(or a stub under the floor)
    install --> fail: no usable binary
    fail --> [*]: exit 1, backoff
    install --> loop

    loop --> watch: a terminal is running
    watch --> pin: /health reports a build
    watch --> kill: reachable, build null,<br/>past MT5_IPC_GRACE
    watch --> loop: API unreachable<br/>(not the terminal's fault)
    kill --> loop: terminal taken down
    pin --> loop: copy kept in<br/>/opt/wineprefix/mt5-pin

    loop --> restore: no terminal running
    restore --> snapshot: on-disk binary is not the pin<br/>-> put the pin back
    snapshot --> launch: copy what is about to run
    launch --> loop: wine terminal64.exe exits
```

The two things that make this work, both learned the hard way:

1. **The copy is taken before the launch, not after the exit.** A self-update
   replaces the binary and *then* exits, so reading the file back once Wine
   returns pins the build that broke.
2. **The proof is `/health` reporting a build, not uptime.** A dead-IPC build
   runs a GUI for hours. Pinning happens while the terminal is up, the first
   time the binding answers — a container healthy for a month would otherwise
   never pin at all, and its first exit is the update that broke it.

`MT5_PIN_TERMINAL=0` disables all of it — restoring, snapshotting and pinning
— so testing a build cannot overwrite the known-good copy.

## How the image is built

```mermaid
graph LR
    g["golang:1.14<br/>build easy-novnc"] --> b
    p["tobix/pywine:3.13<br/>trixie, Wine + Windows Python"] --> b
    b["build stage<br/>apt - winehq-devel 12.0-rc2 - wine pip<br/>xvfb-run run-mt5.sh BUILD_MODE=1"]
    b --> f["FROM scratch<br/>COPY --from=build / /"]
    f --> img["~9.4GB image"]

    style img fill:#2d3748,color:#fff
```

Two things about this are worth knowing before changing it:

- **The flatten is deliberate.** BuildKit has no `--squash`, and copying the
  finished filesystem into a fresh image is the supported way to drop what a
  later layer overwrote. The cost is pull caching: one layer means any change
  re-pulls everything. Metadata is not inherited through `scratch`, so `ENV`,
  `ENTRYPOINT`, `EXPOSE` and `WINEPREFIX` are all restated.
- **The install runs at build time under `xvfb-run`.** The installer needs a
  display even with `/auto`. It also returns **exit code 1 on success**, so the
  build tests for the installed binary's size rather than the exit status.

## Startup order

```
entrypoint.sh
  ├─ Clean stale state (X11 locks, login marker, login ini, algo trading config)
  ├─ vnc-auth.sh (set VNC password)
  └─ supervisord
       ├─ Priority 0: VNC server + noVNC web proxy
       ├─ Priority 1: Nginx, Openbox (window manager)
       ├─ Priority 2: MT5 terminal (wine terminal64.exe /portable /config:C:\login.ini)
       ├─ Priority 3: Auto-login (IPC: connected → trade_allowed, Ctrl+E only if off → marker)
       └─ Priority 4: FastAPI server (connects to MT5 via IPC pipe)
```

All heavy work (pip, MT5 install, Wine upgrade) happens at **build time**. At runtime, it's just starting processes — no installs, no upgrades.

> [!NOTE]
> **Login**: `run-mt5.sh` writes `C:\login.ini` (`[Common]` `Login`, `Password`, `Server`, `NewsEnable=0`; CRLF; mode 600) from `MT5_LOGIN`/`MT5_PASSWORD`/`MT5_SERVER` before each launch and deletes it once the journal shows a login, or after `MT5_LOGIN_INI_TTL` (90 s). The VNC typing path is gone: under Wine 12.0-rc2 the Login dialog renders black. It also used to dismiss the LiveUpdate popup; the config launch measured on 2026-12-15 reached `connected` without that.

## Failure modes, and how each one reads

| What is wrong | How it presents |
| --- | --- |
| Terminal not running | API `-10003`, then the API exits so supervisord restarts it with a fresh wineserver |
| Terminal up, IPC dead | `/health` answers with `build: null`; the launcher restarts the terminal after `MT5_IPC_GRACE` |
| Algo trading switched off | Orders refused with retcode `10027`; `common.ini` is re-asserted before every launch |
| Credentials rejected (`-6`) or algo off (`-8`) | No restart — a restart cannot fix either, and retrying turns a config mistake into a loop |
| `pgrep` missing | `terminal_running()` false forever, so the loop relaunches a live terminal. `procps` must be in the image |
| Fresh volume | No terminal in older images, so `run-mt5.sh` installs MetaQuotes' *current* build — not a known one |

## Related

- [`server-setup.md`](server-setup.md) — provisioning the host
- [`github-actions-setup.md`](github-actions-setup.md) — the build pipeline's secrets
- `MT5/docker-compose.yml` — the volume and port reasoning, at length
- `docs/tick-feed.md` — why there is **no** push feed, and what answers the
  sampling argument without MQL5
