"""Wait until the running terminal is logged in to its broker, over IPC.

    wine python -u /root/confirm_login.py

A terminal with no broker session answers `initialize()` with (-10005, 'IPC
timeout'), measured 2026-12-15, so a True there plus `connected` is the login.
Prints one verdict line, `LOGIN CONFIRMED` or `LOGIN NOT CONFIRMED`, which
`auto_login_wrapper.sh` reads; `wine python` may outlive the script.
"""

from __future__ import annotations

import os
import sys
import time

CONFIRMED = "LOGIN CONFIRMED"
NOT_CONFIRMED = "LOGIN NOT CONFIRMED"


def probe(mt5) -> tuple[bool, str]:
    """(connected, what was seen). No path: a path would launch a terminal
    outside run-mt5.sh, without the login config."""
    if not mt5.initialize(timeout=int(os.environ.get("LOGIN_IPC_TIMEOUT_MS", "10000"))):
        return False, f"initialize failed {mt5.last_error()}"
    try:
        info = mt5.terminal_info()
        if info is None:
            return False, f"terminal_info is None {mt5.last_error()}"
        seen = f"connected={info.connected} trade_allowed={info.trade_allowed} build={info.build}"
        return bool(info.connected), seen
    finally:
        mt5.shutdown()


def main() -> int:
    deadline = time.monotonic() + float(os.environ.get("LOGIN_WAIT", "300"))
    pause = float(os.environ.get("LOGIN_POLL", "5"))
    try:
        import MetaTrader5 as mt5
    except Exception as exc:
        print(f"{NOT_CONFIRMED}: cannot import MetaTrader5: {exc}")
        return 1

    attempt = 0
    while True:
        attempt += 1
        try:
            ok, seen = probe(mt5)
        except Exception as exc:
            ok, seen = False, f"raised {exc!r}"
        if ok:
            print(f"{CONFIRMED}: {seen}")
            return 0
        print(f"not logged in yet (attempt {attempt}): {seen}")
        if time.monotonic() + pause >= deadline:
            print(f"{NOT_CONFIRMED}: last seen {seen}")
            return 1
        time.sleep(pause)


if __name__ == "__main__":
    sys.exit(main())
