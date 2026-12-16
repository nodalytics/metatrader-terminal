# MetaTrader 5 Terminal & API

A professional, dockerized environment for MetaTrader 5, providing both a VNC-accessible desktop interface and a programmatic FastAPI interface.

## 🏗️ What is in here

This repository packages everything needed to run a reliable MT5 instance on a Linux server:

-   **MT5 Terminal (Docker)**: A Wine-based container running the MetaTrader 5 desktop client, accessible via VNC (web and client).
-   **FastAPI Service**: A modern, high-performance API for interacting with the MT5 terminal programmatically.
-   **WebSocket Stream**: `/api/v1/stream` pushes quotes, positions and account state **as they change**, so a client is not blind between polls. MT5 has no push API, so one loop inside the process that already holds the terminal connection does the polling and sends only differences. See [Streaming](docs/api-reference.md#streaming).
-   **Nginx Proxy**: Pre-configured proxy settings for handling SSL, WebSockets, and subdomain routing.
-   **CI/CD**: GitHub Actions workflows for automated Docker builds and remote EC2 deployment.

For what runs where, how a request reaches the terminal, and why Wine is
in the picture at all, see **[Architecture](docs/architecture.md)**.

## ⚠️ An IPC timeout means no broker connection

**`initialize()` returning `(-10005, 'IPC timeout')` is a connection fault, not
a version fault.** Measured 2026-12-16: terminal build **6411** with
`MetaTrader5==5.0.6231` (`MT5/assets/requirements.txt`) returns
`initialize: True (1, 'Success')`, `connected True`, `trade_allowed True`. The
same pair timed out for three days while the terminal had no broker.

What breaks it is **a wineprefix that does not know the broker's server**. A
generic MetaQuotes installer registers only `MetaQuotes Ltd.`, so the `Server=`
name in `login.ini` resolves to nothing — and the terminal then *attempts
nothing and logs nothing*. No connect line, no `authorization failed`, just a
journal that stops after startup. Meanwhile the terminal looks healthy: logged
in by title bar, fully rendered, serving VNC, charts drawn from whatever history
was cached. `servers.dat` is encrypted and cannot be grepped; the tell is that
**no file under `Config/` contains the broker's name**.

**Only the GUI can fix it.** The built-in MCP server's tools cover orders,
positions, account and history, but include no login, connect or broker call.
Over VNC: *File → Open an Account*, type the company, press **Find your
company**, and select the right legal entity — several may share a brand, and
only the one that owns your server works. The terminal registers the server and
connects on the spot (`terminal synchronized with ...`, `trading has been
enabled`). Then `supervisorctl start auto-login` writes the readiness marker and
the API binds.

**Deleting the wineprefix volume destroys that registration**, and it cannot be
restored from the image — budget a GUI session after any prefix loss, or back up
`Config/servers.dat` and `Config/accounts.dat` outside the volume.

**When the API does not answer, run this first:**

```bash
docker exec <container> bash /root/terminal_state.sh
```

It reports the process (via `pgrep -f`: `ps -eo comm` does not list Wine's
Windows processes, so a running terminal reads as absent), the window inventory
against the root's size, established sockets, the journal tail, and the
build/package pair. An `IPC timeout` alone cannot tell a dead terminal from a
wedged, unrendered or disconnected one, and those want opposite fixes.

## 📁 Repository Structure

```text
├── .github/workflows/  # CI/CD pipelines (Build/Test, Deploy, Packages)
├── MT5/                # Dockerized MT5 Terminal & FastAPI code
├── packages/
│   ├── nautilus-mt5/   # NautilusTrader adapter    (installable package)
│   └── mcp-server/     # MCP server over the API   (installable package)
├── docs/               # In-depth setup and CI/CD documentation
├── nginx/              # Nginx site configurations and snippets
├── Server/             # Legacy/Development server logic
├── pyproject.toml      # uv workspace root (the two packages above)
└── README.md           # You are here
```

## 🚀 Getting Started

### Prerequisites
- Docker and Docker Compose installed.
- (Optional) Nginx for production routing.
- **On ARM hosts** (Apple Silicon, AWS Graviton): amd64 emulation. Run
  `./scripts/arm-preflight.sh` first.

> [!IMPORTANT]
> **This image is amd64, and there is no native ARM build to make.**
> MetaTrader 5 is an x86-64 *Windows* binary, and WineHQ publishes no arm64
> packages — so an arm64 image would need an x86 emulation layer inside it as
> well as Wine, with no guarantee the terminal's GUI survives.
>
> On ARM the amd64 image runs under QEMU instead. That works, and it is slower:
> expect the VNC desktop to feel sluggish, while the API stays responsive.
> `docker-compose.yml` pins `platform: linux/amd64` so the pull resolves
> instead of failing with "no matching manifest", and
> `scripts/arm-preflight.sh` checks emulation is registered — without it the
> container starts and dies with `exec format error`, which names neither the
> cause nor the fix.

### Quick Start (Local)

1.  **Clone the Repo**:
    ```bash
    git clone https://github.com/nodalytics/metatrader-terminal.git
    cd metatrader-terminal
    ```

2.  **Environment Setup**:
    Copy the example environment file and fill in your MT5 credentials:
    ```bash
    cp MT5/.env.example .env
    ```

3.  **Launch**:

    **With Docker Compose:**
    ```bash
    docker compose -f MT5/docker-compose.yml --env-file .env up -d
    ```

    **With Docker (standalone):**
    ```bash
    docker run -d \
      --name mt5-terminal \
      -p 127.0.0.1:6901:6901 \
      -p 127.0.0.1:8000:8000 \
      -e MT5_LOGIN=12345678 \
      -e MT5_PASSWORD=your_password \
      -e MT5_SERVER=YourBroker \
      -e VNC_PASSWORD=password \
      ghcr.io/nodalytics/mt5-terminal:latest
    ```

4.  **Access**:
    - **MT5 VNC (Web)**: `http://localhost:6901` (User: `mt5_user`, Pass: `password`)
    - **FastAPI Docs**: `http://localhost:8000/docs`

> [!TIP]
> **Auto-Login**: When `MT5_LOGIN`, `MT5_PASSWORD`, and `MT5_SERVER` are set, the terminal logs in on startup from a config file written from those variables (mode 600, deleted once the terminal has logged in or after 90 s). The FastAPI server starts only after the terminal reports a broker connection over IPC and AutoTrading is confirmed.

> [!NOTE]
> **Startup Time**: The full startup (VNC + MT5 launch + auto-login + API) takes approximately **2 minutes**. Most of this time is the MT5 terminal connecting to your broker's server. The API will not be available until login is verified.

## 📖 Documentation

| Document | What it covers |
| --- | --- |
| [Architecture](docs/architecture.md) | What runs where, a request's path, the pin, the build |
| [API reference](docs/api-reference.md) | Every endpoint, with request and response shapes |
| [Driving this API from a client](docs/client-guide.md) | Worked client code, and what a trustworthy reply looks like |
| [Configuration](docs/configuration.md) | Every environment variable and what it does |
| [The tick feed](docs/tick-feed.md) | Pushing ticks with an EA instead of polling for them |
| [Transport](docs/transport.md) | In-process or over rpyc, and what each is for |
| [Remote access](docs/remote-access.md) | Reaching the terminal from another box |
| [Packages](docs/packages.md) | The two installable clients in `packages/` |
| [Server setup](docs/server-setup.md) | Preparing the host |
| [CI/CD setup](docs/github-actions-setup.md) | The build pipeline's secrets |

## 🧪 Tests

```bash
cd MT5/api
pip install -r requirements.txt
python -m pytest tests/unit -q      # no container, no Wine, no broker
python -m pytest tests -q           # integration; needs a running container
```

`tests/unit` runs the **real** application against a fake `MetaTrader5` module
installed into `sys.modules` before `app` is imported. Only the terminal is
replaced, so what is under test is the actual routing, serialisation and
argument passing.

That matters because the fake is **strict where the real package is strict**.
`positions_get` there refuses a `magic=` keyword exactly as MetaTrader's does,
which is what caught the position filter passing one. A permissive mock would
have accepted it and the tests would have passed while the endpoint failed.

`tests/` remains integration tests against a live container, for anything that
needs a real market.

## 🤝 Contributing

Contributions are welcome! Please fork the repository and submit a pull request.
