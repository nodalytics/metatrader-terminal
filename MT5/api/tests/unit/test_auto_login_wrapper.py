"""`auto_login_wrapper.sh`: the marker it writes is a promise that the desk can act.

`run-server.sh` blocks on `/tmp/login_complete` before starting the API, so the marker is the
last gate before the service answers anything. It is written only after `confirm_login.py`
reports a broker connection over IPC and `toggle_algo.py` reports `trade_allowed`.

**The tests that matter most are `test_no_marker_without_a_broker_connection` and
`test_no_marker_when_autotrading_cannot_be_turned_on`.** Each is a silent failure otherwise:
an API serving a terminal that is not logged in, or one that refuses every order with 10027.
"""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
WRAPPER = HERE.parent.parent.parent / "assets" / "auto_login_wrapper.sh"

LOGIN_OK = "LOGIN CONFIRMED: connected=True trade_allowed=True build=6410"
LOGIN_FAILED = "LOGIN NOT CONFIRMED: last seen initialize failed (-10005, 'IPC timeout')"

#: What `toggle_algo.py` prints on each of its outcomes, copied from the script.
ALGO_ON = "AutoTrading is on (confirmed on attempt 1)."
ALGO_PRESSED = "AutoTrading is on."
ALGO_STUCK = "could not turn AutoTrading on - orders will be refused (10027)."
ALGO_NO_MT5 = "cannot reach MT5: No module named 'MetaTrader5'"

#: A `wine` that answers for whichever script it was handed and records the call, so a
#: test can say the toggle ran only after a confirmed login. `"$*"` because both are
#: invoked `wine python -u <script>`. `$TERMINAL_UP` drives the stub `pgrep`.
STUB = """#!/bin/bash
case "$*" in
    *confirm_login.py)
        echo called >> "$LOGIN_CALLS"
        printf '%s\\n' "$LOGIN_SAYS"
        [ -n "$LOGIN_HANGS" ] && sleep "$LOGIN_HANGS"
        ;;
    *toggle_algo.py)
        echo called >> "$TOGGLE_CALLS"
        printf '%s\\n' "$TOGGLE_SAYS"
        [ -n "$TOGGLE_HANGS" ] && sleep "$TOGGLE_HANGS"
        ;;
esac
exit 0
"""

PGREP = """#!/bin/sh
[ "$TERMINAL_UP" = 1 ]
"""


@pytest.fixture
def run(tmp_path):
    """Drive the real wrapper against a stub `wine` and `pgrep`, and report what it decided."""
    # Everything this test owns lives under `boot/`: the autouse fixture in `conftest.py`
    # puts its own `login_complete` straight in `tmp_path`, and sharing that name made every
    # assertion about this script's marker pass vacuously.
    boot = tmp_path / "boot"
    stubs = boot / "stubs"
    stubs.mkdir(parents=True)
    for name, body in (("wine", STUB), ("pgrep", PGREP)):
        (stubs / name).write_text(body)
        (stubs / name).chmod(0o755)

    marker = boot / "login_complete"
    toggles = boot / "toggle_calls"
    logins = boot / "login_calls"

    def go(
        login_says=LOGIN_OK, login_hangs="", terminal_up="1",
        toggle_says=ALGO_ON, hangs="", require_algo=None, rounds=1, wait=3, login_wait=3,
    ):
        env = {
            "PATH": f"{stubs}:/usr/bin:/bin",
            "LOGIN_SAYS": login_says,
            "LOGIN_HANGS": login_hangs,
            "LOGIN_CALLS": str(logins),
            "TERMINAL_UP": terminal_up,
            "TOGGLE_SAYS": toggle_says,
            "TOGGLE_HANGS": hangs,
            "TOGGLE_CALLS": str(toggles),
            "AUTO_LOGIN_LOG": str(boot / "auto_login.log"),
            "TOGGLE_ALGO_LOG": str(boot / "toggle_algo.log"),
            "LOGIN_MARKER": str(marker),
            "ASSETS_DIR": str(boot),
            "LOGIN_WAIT": str(login_wait),
            "ALGO_ROUNDS": str(rounds),
            "ALGO_WAIT": str(wait),
        }
        if require_algo is not None:
            env["MT5_REQUIRE_ALGO"] = require_algo
        done = subprocess.run(
            ["bash", str(WRAPPER)], env=env, capture_output=True, text=True, timeout=180
        )

        def count(path):
            return len(path.read_text().splitlines()) if path.exists() else 0

        return {
            "code": done.returncode,
            "out": done.stdout,
            "marker": marker.exists(),
            "toggles": count(toggles),
            "logins": count(logins),
        }

    return go


def test_the_marker_waits_on_autotrading(run):
    """The ordinary boot: login, confirm, then write the marker."""
    got = run()
    assert got["code"] == 0
    assert got["marker"] is True
    assert got["toggles"] == 1
    assert "trade_allowed is true" in got["out"]


def test_a_press_that_takes_also_counts(run):
    """`toggle_algo.py` prints a different line when it had to press. Both are a pass."""
    got = run(toggle_says=ALGO_PRESSED)
    assert got["code"] == 0
    assert got["marker"] is True


def test_no_marker_when_autotrading_cannot_be_turned_on(run):
    """The one that matters: no confirmation, no marker, so the API never serves.

    `run-server.sh` waits on the marker forever, and the wrapper's supervisord program
    does not restart, so this leaves the container plainly down instead of quietly
    useless. That is the trade this change makes deliberately.
    """
    got = run(toggle_says=ALGO_STUCK, rounds=2)
    assert got["code"] == 1
    assert got["marker"] is False
    # Both rounds were spent trying, rather than failing on the first read.
    assert got["toggles"] == 2
    assert "10027" in got["out"]


def test_cannot_reach_mt5_is_not_a_confirmation(run):
    """The failure seen in the container: the toggle run under a python without the binding."""
    got = run(toggle_says=ALGO_NO_MT5)
    assert got["code"] == 1
    assert got["marker"] is False


def test_a_hanging_toggle_is_not_a_confirmation(run):
    """Silence is not a pass, and this is why the verdict comes from the log, not `$?`."""
    got = run(toggle_says="", hangs="20", wait=2)
    assert got["code"] == 1
    assert got["marker"] is False


def test_require_algo_zero_serves_reads(run):
    """The escape hatch: a deliberate read-only bridge still gets its marker."""
    got = run(toggle_says=ALGO_STUCK, require_algo="0")
    assert got["code"] == 0
    assert got["marker"] is True
    assert "serve reads" in got["out"]


def test_requiring_autotrading_is_the_default(run):
    """Unset means required. A deploy that forgets the variable must fail closed."""
    assert run(toggle_says=ALGO_STUCK, require_algo=None)["marker"] is False


def test_no_marker_without_a_broker_connection(run):
    """The Wine 12 failure: the terminal up, IPC answering -10005, no broker session."""
    got = run(login_says=LOGIN_FAILED)
    assert got["code"] == 1
    assert got["marker"] is False
    assert got["logins"] == 1
    assert "did not report a broker connection" in got["out"]


def test_a_failed_login_never_reaches_the_toggle(run):
    """Pressing Ctrl+E at a terminal with no session decides nothing and can leave it off."""
    got = run(login_says=LOGIN_FAILED)
    assert got["toggles"] == 0


def test_a_hanging_login_check_is_not_a_login(run):
    """Silence is not a pass: the wait is bounded by LOGIN_WAIT plus 30s for wine."""
    got = run(login_says="", login_hangs="60", login_wait=1)
    assert got["code"] == 1
    assert got["marker"] is False


def test_no_terminal_means_no_ipc_probe(run):
    """`initialize()` with no terminal running starts one without the login config."""
    got = run(terminal_up="0", login_wait=1)
    assert got["code"] == 1
    assert got["logins"] == 0
    assert got["marker"] is False


def test_the_login_check_comes_first(run):
    """Control for the failure tests above: the same stubs let a connected terminal through."""
    got = run()
    assert got["logins"] == 1
    assert got["toggles"] == 1
    assert got["marker"] is True
    assert "LOGIN CONFIRMED" in got["out"]
