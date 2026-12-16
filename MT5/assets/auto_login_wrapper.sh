#!/bin/bash
# Confirm the terminal is logged in over IPC, confirm AutoTrading against it,
# then create the marker `run-server.sh` waits on before starting the API. So
# the marker means "a desk that can act", not "credentials were typed".
#
# The login itself is run-mt5.sh's startup config. This script types nothing:
# the VNC login path was removed because under Wine 12.0-rc2 the Login dialog
# renders black and vncdotool timed out with 0 framebuffer updates.

# Overridable so the tests can drive this script against stubs.
LOG=${AUTO_LOGIN_LOG:-/tmp/auto_login.log}
ALGO_LOG=${TOGGLE_ALGO_LOG:-/tmp/toggle_algo.log}
LOGIN_MARKER=${LOGIN_MARKER:-/tmp/login_complete}
ASSETS=${ASSETS_DIR:-/root}
# Bounds the whole IPC wait. confirm_login.py polls inside it.
LOGIN_WAIT=${LOGIN_WAIT:-300}
ALGO_ROUNDS=${ALGO_ROUNDS:-3}
ALGO_WAIT=${ALGO_WAIT:-60}
REQUIRE_ALGO=${MT5_REQUIRE_ALGO:-1}
export LOGIN_WAIT

# `toggle_algo.py` reads `terminal_info().trade_allowed`, presses Ctrl+E only
# on a mismatch, and re-reads. Watched through its log, never `$?`: `wine
# python` can outlive the script, and a hang must not read as a pass. `-u`
# because a redirected stdout is block-buffered.
confirm_autotrading() {
    local round i pid
    for round in $(seq 1 "$ALGO_ROUNDS"); do
        : > "$ALGO_LOG"
        wine python -u "$ASSETS/toggle_algo.py" >> "$ALGO_LOG" 2>&1 &
        pid=$!
        for i in $(seq 1 "$ALGO_WAIT"); do
            if grep -q "AutoTrading is on" "$ALGO_LOG" 2>/dev/null; then
                kill $pid 2>/dev/null
                return 0
            fi
            # Both of the script's own verdicts of failure. Breaking on them
            # keeps a decided failure from waiting out the whole timeout.
            if grep -qE "could not turn AutoTrading on|cannot reach MT5" \
                "$ALGO_LOG" 2>/dev/null; then
                break
            fi
            sleep 1
        done
        kill $pid 2>/dev/null
        echo "AutoTrading not confirmed (round ${round}/${ALGO_ROUNDS}):"
        cat "$ALGO_LOG" 2>/dev/null
        [ "$round" -lt "$ALGO_ROUNDS" ] && sleep 5
    done
    return 1
}

# Watched through its log like the toggle, for the same reason. Before each
# probe a terminal must be up: `initialize()` with no terminal running starts
# one outside run-mt5.sh, without the login config, and that one never logs in.
confirm_login() {
    local i pid
    : > "$LOG"
    for i in $(seq 1 "$LOGIN_WAIT"); do
        pgrep -f 'terminal64.exe' >/dev/null 2>&1 && break
        sleep 1
    done
    if ! pgrep -f 'terminal64.exe' >/dev/null 2>&1; then
        echo "no terminal64.exe running after ${LOGIN_WAIT}s" >> "$LOG"
        return 1
    fi
    wine python -u "$ASSETS/confirm_login.py" >> "$LOG" 2>&1 &
    pid=$!
    # The script stops itself at LOGIN_WAIT; the extra 30s is for wine.
    for i in $(seq 1 $((LOGIN_WAIT + 30))); do
        if grep -q "LOGIN CONFIRMED" "$LOG" 2>/dev/null; then
            kill $pid 2>/dev/null
            return 0
        fi
        if grep -q "LOGIN NOT CONFIRMED" "$LOG" 2>/dev/null; then
            break
        fi
        sleep 1
    done
    kill $pid 2>/dev/null
    return 1
}

echo "Waiting up to ${LOGIN_WAIT}s for the terminal to report a broker connection over IPC..."
if ! confirm_login; then
    echo "The terminal did not report a broker connection; no marker, the API will not start."
    echo "Check MT5_LOGIN, MT5_PASSWORD and MT5_SERVER, and the terminal journal."
    tail -n 5 "$LOG" 2>/dev/null
    # An IPC timeout does not say whether the terminal is dead, wedged or
    # merely never rendered. This does, in the same log, while the evidence
    # is still live - the next reader should not have to go and look.
    bash "$ASSETS/terminal_state.sh" 2>&1
    exit 1
fi
grep -m1 "LOGIN CONFIRMED" "$LOG"

if confirm_autotrading; then
    echo "AutoTrading confirmed against the terminal: trade_allowed is true."
elif [ "$REQUIRE_ALGO" = "0" ]; then
    echo "AutoTrading could NOT be confirmed, and MT5_REQUIRE_ALGO=0, so the"
    echo "API will start and serve reads. Every order will be refused (10027)."
else
    echo "AutoTrading could NOT be confirmed, so the marker is not being"
    echo "created and the API will not start. A desk that decides and cannot"
    echo "act is worse than one that is plainly down."
    echo "Set MT5_REQUIRE_ALGO=0 to serve reads from a terminal that cannot trade."
    exit 1
fi
echo "1" > "$LOGIN_MARKER"
echo "Marker created."
exit 0
