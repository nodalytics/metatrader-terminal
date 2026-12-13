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
| `MT5_SETUP_URL` | Installer to fetch, for pinning a terminal build | MetaQuotes' *latest* |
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
testing that hypothesis means installing a specific version. Point
`MT5_SETUP_URL` at a versioned installer to do it.

**The pin holds.** `run-mt5.sh` writes `LiveUpdateMode=2` before the terminal's
first launch, so it will not upgrade itself out from under the pin. And whatever
is installed, `/health` reports `build`, so the version behind a regression is
answerable from the data rather than from memory.

---

[← back to the README](../README.md)
