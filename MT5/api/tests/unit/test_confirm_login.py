"""`confirm_login.py`: the boot gate's answer to "is this terminal logged in to its broker".

A terminal without a broker session answers `initialize()` with (-10005, 'IPC timeout') and
reports itself as initialising, measured on the terminal host 2026-12-15. So the gate is
`initialize()` and then `connected`, polled to a bound, and run against the fake binding here.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path

import fake_mt5
import pytest

SCRIPT = Path(__file__).resolve().parents[3] / "assets" / "confirm_login.py"


def load():
    spec = importlib.util.spec_from_file_location("confirm_login", SCRIPT)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mod = load()


@pytest.fixture
def gate(monkeypatch, capsys):
    monkeypatch.setenv("LOGIN_WAIT", "0.3")
    monkeypatch.setenv("LOGIN_POLL", "0.05")

    def go():
        code = mod.main()
        return code, capsys.readouterr().out

    return go


def test_a_connected_terminal_is_confirmed(gate, terminal):
    terminal.calls.clear()
    code, out = gate()
    assert code == 0
    assert f"{mod.CONFIRMED}: connected=True trade_allowed=True" in out


def test_an_ipc_timeout_is_not_a_login(gate, terminal):
    """The state measured on Wine 12 before the config login: initialize() fails."""
    terminal.initialized = False
    terminal.error = (-10005, "IPC timeout")
    code, out = gate()
    assert code == 1
    assert mod.CONFIRMED + ":" not in out
    assert f"{mod.NOT_CONFIRMED}: last seen initialize failed (-10005, 'IPC timeout')" in out
    # Polled, not one look and give up.
    assert out.count("not logged in yet") >= 2


def test_ipc_up_but_no_broker_is_not_a_login(gate, terminal):
    terminal.connected = False
    code, out = gate()
    assert code == 1
    assert "connected=False" in out


def test_a_login_that_arrives_late_is_confirmed(gate, terminal, monkeypatch):
    """Login takes tens of seconds after start; the bound has to cover it."""
    terminal.connected = False
    real = fake_mt5.terminal_info
    seen = {"n": 0}

    def later():
        seen["n"] += 1
        terminal.connected = seen["n"] >= 3
        return real()

    monkeypatch.setattr(fake_mt5, "terminal_info", later)
    code, out = gate()
    assert code == 0
    assert "attempt 2" in out


def test_initialize_is_never_given_a_path(gate, terminal):
    """With a path the binding launches a terminal itself, outside run-mt5.sh and without
    the login config - and then run-mt5.sh sees one running and never launches its own."""
    terminal.calls.clear()
    gate()
    inits = [c for c in terminal.calls if c[0] == "initialize"]
    assert inits
    assert all(args == () and "path" not in kwargs for _, args, kwargs in inits)
    assert ("shutdown", (), {}) in terminal.calls
