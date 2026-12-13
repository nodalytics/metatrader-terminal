# Environment variables

The project uses the following key variables in your `.env`:

| Variable | Description | Default |
| :--- | :--- | :--- |
| `VNC_USER` | Username for VNC access | `mt5_user` |
| `VNC_PASSWORD` | Password for VNC access | `password` |
| `MT5_LOGIN` | Your MT5 account login number | `0` |
| `MT5_PASSWORD` | Your MT5 trading password | - |
| `MT5_SERVER` | Your broker's server name (e.g. `Deriv-Demo`) | - |
| `MT5_API_PORT` | Port for the FastAPI service | `8000` |
| `API_KEY_SEED` | Seed for API key authentication | - |
| `MT5_SETUP_URL` | Where the *first* install is fetched from. Cannot select a build: MetaQuotes serves only *latest* | MetaQuotes' *latest* |
| `MT5_PIN_TERMINAL` | Restore the last terminal that proved itself; `0` lets an update stand | `1` |
| `EA_FEED_ENABLED` | Listen for `TillTickFeed.mq5`, so the stream pushes instead of polling | `true` |
| `EA_FEED_HOST` | Where that listener binds. **Loopback.** | `127.0.0.1` |
| `EA_FEED_PORT` | Its port, which the EA's `Port` input must match | `18823` |

### Pinning a terminal build

`MT5_SETUP_URL` is unset by default, so the image installs whatever MetaQuotes
currently publishes. That is the right default: a build pinned a year ago is a
build a broker may refuse, and being unable to install is worse than installing
something new.

It is overridable because a bad terminal build is a real failure mode - one
build broke the Python binding's IPC where the previous one was fine - and
testing that hypothesis means installing a specific version. **MetaQuotes
publishes no versioned installer**, though: that URL serves only *latest*, so
testing a specific build means serving an installer you archived yourself.

**The installer pin is not the defence, because the pin does not hold.**
`LiveUpdateMode=2` is written before the first launch and MetaTrader has
replaced its own `terminal64.exe` anyway - twice, costing three days in
September 2026 and five in December.

What works instead is keeping a copy. `MT5_PIN_TERMINAL=1`, the default,
snapshots the binary before each launch and keeps that snapshot once `/health`
reports a `build` for it. That answer is the proof that matters: the build which
cost five days ran a GUI for hours while answering nothing. The launcher
restores the copy whenever the file on disk is not the one that answered.

**Set `MT5_PIN_TERMINAL=0` before a deliberate reinstall**, or the restore will
revert it. `PROVEN_BUILD` in `/opt/wineprefix/mt5-pin` records the pinned size
and sha256 in a plain file, readable without the IPC - which matters because
`/health` reports `build` through `terminal_info()`, so the build is unknowable
exactly when a bad one has taken the binding away.

[Architecture](architecture.md) has the full sequence.

---

[← back to the README](../README.md)
