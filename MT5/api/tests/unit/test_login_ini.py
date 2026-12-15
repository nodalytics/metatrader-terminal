"""`login_ini.sh`: the startup config that logs the terminal in holds the trading password.

Under Wine 12.0-rc2 the Login dialog renders black, so the terminal is logged in by
`/config:` instead of VNC typing. These pin what makes that safe to leave on a persistent
volume for ninety seconds: CRLF as measured, mode 600, nothing printed, and deleted on login
or on a bound, never on a login line left over from an earlier launch.
"""

from __future__ import annotations

import stat
import subprocess
import time
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
SCRIPT = HERE.parent.parent.parent / "assets" / "login_ini.sh"

PASSWORD = "p@ss w$rd\\`x'\"%s"


@pytest.fixture
def sh(tmp_path):
    """Source the real script and run `body` in bash, with a `pgrep` that finds nothing."""
    stubs = tmp_path / "stubs"
    stubs.mkdir()
    pgrep = stubs / "pgrep"
    pgrep.write_text("#!/bin/sh\nexit 1\n")
    pgrep.chmod(0o755)
    logs = tmp_path / "logs"
    logs.mkdir()
    ini = tmp_path / "drive_c" / "login.ini"
    ini.parent.mkdir()

    def go(body, login="6258778", password=PASSWORD, server="Deriv-Demo", ttl="4"):
        env = {
            "PATH": f"{stubs}:/usr/bin:/bin",
            "MT5_LOGIN": login,
            "MT5_PASSWORD": password,
            "MT5_SERVER": server,
            "MT5_LOGIN_INI": str(ini),
            "MT5_LOG_DIR": str(logs),
            "MT5_LOGIN_INI_TTL": ttl,
        }
        return subprocess.run(
            ["bash", "-c", f'. "{SCRIPT}"; {body}'],
            env=env, capture_output=True, text=True, timeout=60,
        )

    go.ini = ini
    go.logs = logs
    return go


def journal(logs: Path, *lines: str) -> None:
    """MT5's journal: UTF-16LE, one file per day."""
    path = logs / "20261215.log"
    old = path.read_bytes() if path.exists() else b""
    path.write_bytes(old + "".join(f"{line}\r\n" for line in lines).encode("utf-16-le"))


def test_the_ini_is_crlf_mode_600_and_verbatim(sh):
    done = sh("write_login_ini")
    assert done.returncode == 0, done.stderr
    raw = sh.ini.read_bytes()
    assert raw == (
        b"[Common]\r\nLogin=6258778\r\nPassword=" + PASSWORD.encode()
        + b"\r\nServer=Deriv-Demo\r\nNewsEnable=0\r\n"
    )
    assert stat.S_IMODE(sh.ini.stat().st_mode) == 0o600
    assert not Path(f"{sh.ini}.tmp").exists()


def test_writing_it_prints_nothing(sh):
    done = sh("write_login_ini")
    assert sh.ini.exists()
    assert PASSWORD not in done.stdout + done.stderr
    assert done.stdout + done.stderr == ""


@pytest.mark.parametrize("login", ["0", "", "12a"])
def test_no_account_writes_no_ini(sh, login):
    """The image's default MT5_LOGIN is 0: launch without a config, as before."""
    assert sh("write_login_ini", login=login).returncode == 1
    assert not sh.ini.exists()


def test_a_line_break_in_the_password_is_refused(sh):
    """It would end the Password line and start another key."""
    done = sh("write_login_ini", password="abc\r\nServer=evil")
    assert done.returncode == 1
    assert not sh.ini.exists()
    assert "abc" not in done.stdout + done.stderr


def test_it_is_removed_once_the_terminal_logs_in(sh):
    """A login line newer than the count taken before launch ends the wait early."""
    body = (
        "write_login_ini; sleep 30 & p=$!; before=$(login_lines); "
        "(sleep 1; printf \"'6258778': authorized on Deriv-Demo\\r\\n\" "
        f"| iconv -f UTF-8 -t UTF-16LE >> '{sh.logs}/20261215.log') & "
        "start=$SECONDS; expire_login_ini $p $before; echo took=$((SECONDS-start)); kill $p"
    )
    journal(sh.logs, "terminal build 6410 started")
    done = sh(body, ttl="20")
    assert done.returncode == 0, done.stderr
    assert not sh.ini.exists()
    assert int(done.stdout.split("took=")[1]) < 5


def test_a_login_from_an_earlier_launch_does_not_remove_it(sh):
    """Same-day journal, old login line: the ini stays until the bound."""
    journal(sh.logs, "'6258778': authorized on Deriv-Demo")
    t0 = time.monotonic()
    done = sh(
        "write_login_ini; sleep 30 & p=$!; before=$(login_lines); "
        "expire_login_ini $p $before; kill $p",
        ttl="4",
    )
    assert done.returncode == 0, done.stderr
    assert time.monotonic() - t0 >= 4
    assert not sh.ini.exists(), "the bound must remove it even with no login"


def test_a_failed_login_is_not_a_login(sh):
    """MT5 logs 'authorization ... failed' on a bad password; that must not end the wait."""
    journal(sh.logs, "'6258778': authorization on Deriv-Demo failed (Invalid account)")
    assert sh("login_lines").stdout.strip() == "0"
    journal(sh.logs, "terminal synchronized with Deriv.com Limited")
    assert sh("login_lines").stdout.strip() == "1"


def test_a_launch_that_died_removes_it_at_once(sh):
    """No wine process and no terminal: nothing is left to read it."""
    done = sh(
        "write_login_ini; true & p=$!; wait $p; start=$SECONDS; "
        "expire_login_ini $p 0; echo took=$((SECONDS-start))",
        ttl="20",
    )
    assert not sh.ini.exists()
    assert int(done.stdout.split("took=")[1]) < 3
