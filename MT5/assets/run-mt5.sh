#!/bin/bash

MT5_DIR="/opt/wineprefix/drive_c/Metatrader-5"
MT5_EXE="$MT5_DIR/terminal64.exe"

# The pin lives outside `C:\Metatrader-5`, because MetaTrader's own updater
# rewrites that directory - the exact agent this defends against - and a pin it
# can delete is no pin at all.
MT5_PIN_DIR="/opt/wineprefix/mt5-pin"
MT5_PINNED="$MT5_PIN_DIR/terminal64.proven.exe"
MT5_CANDIDATE="$MT5_PIN_DIR/terminal64.candidate.exe"
MT5_BUILD_FILE="$MT5_PIN_DIR/PROVEN_BUILD"
MT5_MIN_BYTES=${MT5_MIN_BYTES:-52428800}
# The API writes this once `mt5.initialize()` has returned. Uptime cannot stand
# in for it: 6204 broke the binding while the GUI ran for hours.
IPC_MARKER=${MT5_IPC_MARKER:-/tmp/ipc_proven}
MT5_RESTORES=0
MT5_RESTORE_CAP=3
MT5_SNAPSHOT_OK=0
JUST_INSTALLED=0
mkdir -p "$MT5_PIN_DIR" 2>/dev/null || true

# **A name appearing is not an install finishing.** `terminal64.exe` is created
# at zero bytes and filled as the installer extracts, so polling for the name
# and then killing the prefix destroys the install mid-write. Wait for the size
# to stop moving above a floor instead.
wait_for_install() {
    local want="$1" deadline="$2"
    local waited=0 size=0 last=-1 stable=0
    while [ "$waited" -lt "$deadline" ]; do
        size=$(stat -c '%s' "$want" 2>/dev/null || echo 0)
        if [ "$size" -ge "$MT5_MIN_BYTES" ] && [ "$size" = "$last" ]; then
            stable=$((stable + 1))
            [ "$stable" -ge 3 ] && return 0
        else
            stable=0
        fi
        last="$size"
        sleep 2
        waited=$((waited + 2))
    done
    return 1
}

# `wineserver -w` never returns: WebView2 leaves `MicrosoftEdgeUpdate.exe`
# resident and `-w` waits for every wine process. WebView2 offers no artifact
# worth guessing at, so bound the wait and then take the prefix down; at
# runtime the API is a wine process here, so bound it and never kill.
settle_wine() {
    if [ "$BUILD_MODE" = "1" ]; then
        timeout "${1:-120}" wineserver -w 2>/dev/null || true
        wineserver -k 2>/dev/null || true
    else
        timeout 60 wineserver -w 2>/dev/null || true
    fi
}

# Same size and mtime is taken as identical, because `cmp` on two 120MB files
# runs on every pass of a loop that can spin every two seconds. `cp -p` below
# keeps the mtime, so the steady state never reads either file.
same_file() {
    local a="$1" b="$2" sa sb
    [ -f "$a" ] && [ -f "$b" ] || return 1
    # Nanoseconds, because only the `cp -p` below makes two files share an
    # mtime: an update writes its own, so a second-granularity match could
    # call a same-sized replacement identical and skip the restore.
    sa=$(stat -c '%s %.9Y' "$a" 2>/dev/null) || return 1
    sb=$(stat -c '%s %.9Y' "$b" 2>/dev/null) || return 1
    [ "$sa" = "$sb" ] && return 0
    [ "${sa%% *}" = "${sb%% *}" ] || return 1
    cmp -s "$a" "$b" 2>/dev/null
}

# Snapshot before the run and promote after it. A self-update replaces the
# binary and *then* exits, so reading the file back once wine returns pins the
# build that broke rather than the one that proved itself.
snapshot_candidate() {
    MT5_SNAPSHOT_OK=0
    [ -s "$MT5_EXE" ] || return 0
    if same_file "$MT5_EXE" "$MT5_CANDIDATE"; then
        MT5_SNAPSHOT_OK=1
        return 0
    fi
    if cp -pf "$MT5_EXE" "$MT5_CANDIDATE.tmp" 2>/dev/null &&
        mv -f "$MT5_CANDIDATE.tmp" "$MT5_CANDIDATE" 2>/dev/null; then
        MT5_SNAPSHOT_OK=1
        return 0
    fi
    # A flag, not a deletion: on a full or read-only volume the `rm` fails too,
    # and a stale candidate would then be pinned as the terminal that just ran.
    rm -f "$MT5_CANDIDATE" "$MT5_CANDIDATE.tmp" 2>/dev/null || true
    echo "could not snapshot the terminal before launch - nothing will be pinned" >&2
}

# Written through a temporary name, because a copy interrupted half-way is a
# pin that overwrites a working terminal on every launch afterwards.
promote_candidate() {
    [ "$MT5_SNAPSHOT_OK" = "1" ] || return 0
    [ -s "$MT5_CANDIDATE" ] || return 0
    # Before the equality check: this is the steady state after a restore, and
    # a counter that only resets further down never resets at all.
    MT5_RESTORES=0
    same_file "$MT5_CANDIDATE" "$MT5_PINNED" && return 0
    cp -pf "$MT5_CANDIDATE" "$MT5_PINNED.tmp" 2>/dev/null &&
        mv -f "$MT5_PINNED.tmp" "$MT5_PINNED" 2>/dev/null || {
            rm -f "$MT5_PINNED.tmp" 2>/dev/null || true
            echo "could not pin the terminal that ran" >&2
            return 1
        }
    {
        echo "size=$(stat -c '%s' "$MT5_PINNED" 2>/dev/null)"
        echo "sha256=$(sha256sum "$MT5_PINNED" 2>/dev/null | cut -d' ' -f1)"
        echo "proven_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
        cat "$IPC_MARKER" 2>/dev/null || true
    } > "$MT5_BUILD_FILE.tmp" 2>/dev/null &&
        mv -f "$MT5_BUILD_FILE.tmp" "$MT5_BUILD_FILE" 2>/dev/null ||
        echo "pinned the terminal but could not record which build it is" >&2
    echo "pinned the terminal that ran: $(tr '\n' ' ' < "$MT5_BUILD_FILE" 2>/dev/null)"
}

# A pin is only trustworthy if it still matches the sha256 recorded with it.
pin_is_sound() {
    local recorded
    [ -s "$MT5_PINNED" ] && [ -f "$MT5_BUILD_FILE" ] || return 1
    recorded=$(sed -n 's/^sha256=//p' "$MT5_BUILD_FILE" 2>/dev/null)
    [ -n "$recorded" ] || return 1
    [ "$recorded" = "$(sha256sum "$MT5_PINNED" 2>/dev/null | cut -d' ' -f1)" ]
}

# Capped, because restoring one file out of an update leaves an old terminal
# beside new libraries: if that keeps failing, say so and run what is there
# rather than copying 120MB in a loop forever.
restore_proven_terminal() {
    [ "${MT5_PIN_TERMINAL:-1}" = "1" ] || return 0
    [ "$JUST_INSTALLED" = "1" ] && return 0
    [ -s "$MT5_PINNED" ] || return 0
    same_file "$MT5_EXE" "$MT5_PINNED" && return 0
    if ! pin_is_sound; then
        echo "the pinned terminal does not match its recorded sha256 - not restoring" >&2
        return 0
    fi
    if [ "$MT5_RESTORES" -ge "$MT5_RESTORE_CAP" ]; then
        echo "restored the pin $MT5_RESTORES times and it keeps being replaced - launching what is on disk" >&2
        return 0
    fi
    MT5_RESTORES=$((MT5_RESTORES + 1))
    echo "terminal64.exe is not the build that last ran - restoring the pin ($MT5_RESTORES/$MT5_RESTORE_CAP)" >&2
    cp -pf "$MT5_PINNED" "$MT5_EXE.tmp" 2>/dev/null &&
        mv -f "$MT5_EXE.tmp" "$MT5_EXE" 2>/dev/null || {
            rm -f "$MT5_EXE.tmp" 2>/dev/null || true
            echo "could not restore the pin - launching what is there" >&2
        }
}

# Only install if not already present
# Size, not existence: a killed or truncated install leaves a stub, and `-f`
# would call that installed and launch it forever.
if [ "$(stat -c '%s' "$MT5_EXE" 2>/dev/null || echo 0)" -lt "$MT5_MIN_BYTES" ]; then
    echo "MetaTrader 5 not found. Starting installation..."

    # MetaTrader download url.
    #
    # **Unpinned by default, and pinnable by env var.** MetaQuotes publishes
    # only "latest" at this path, and asking for latest is the right default:
    # a build this image pinned a year ago is a build the broker may refuse to
    # talk to, and being unable to install is worse than installing something
    # new.
    #
    # But a pin has to be *reachable*, because a bad terminal build is a real
    # failure mode here - build 6204 broke the Python binding's IPC while 6140
    # was fine, and the only way to test that hypothesis is to install a
    # specific one. Set MT5_SETUP_URL to a versioned installer to do that.
    #
    # **This pin does not hold, and an earlier version of this comment claimed
    # it did** on the grounds that the LiveUpdate write below disables updating.
    # It does not. `LiveUpdateMode=2` has been baked into every image since
    # 2026-08-26, it was still `2` in the live terminal.ini afterwards - MT5
    # rewrites that file on exit and kept the value - and the terminal
    # nevertheless replaced its own terminal64.exe on 2026-09-29 at 04:32,
    # resetting the Experts switch and taking the desk down for three days.
    #
    # So treat the installer pin as choosing the *first* build and nothing more.
    # Whatever ends up installed, `/health` reports it, which is how the build
    # behind a regression stays answerable after the fact rather than from
    # memory - and that reporting is the durable part, not the pin.
    URL="${MT5_SETUP_URL:-https://download.mql5.com/cdn/web/metaquotes.software.corp/mt5/mt5setup.exe}"
    # WebView2 Runtime download url
    URL_WEBVIEW="https://msedge.sf.dl.delivery.mp.microsoft.com/filestreamingservice/files/c1336fd6-a2eb-4669-9b03-949fc70ace0e/MicrosoftEdgeWebview2Setup.exe"

    # Download.
    #
    # **Bounded on purpose.** `wget -q` alone wedged two independent builds for
    # over an hour each on 2026-12-03, both on this line: wget defaults to
    # twenty retries with no overall deadline, so a stalled CDN connection and
    # a slow one look identical and the build step simply never ends. The run
    # has to be cancelled by hand, and a cancelled build publishes nothing, so
    # a transient CDN stall silently blocks every deploy behind it.
    #
    # A bounded failure is recoverable - the step fails, the log names the URL
    # and CI can be re-run. An unbounded wait is not.
    # `-O` and a hard cap. Without `-O` a retry writes `mt5setup.exe.1` and
    # leaves the truncated first attempt to be executed below; `--timeout`
    # bounds only idle time, so a trickling CDN never trips it.
    WGET="wget -q --timeout=60 --read-timeout=60 --tries=3 --waitretry=15"
    rm -f mt5setup.exe MicrosoftEdgeWebview2Setup.exe mt5setup.exe.* MicrosoftEdgeWebview2Setup.exe.*
    timeout 300 $WGET -O mt5setup.exe "$URL" ||
        { echo "could not fetch the MT5 installer: $URL" >&2; rm -f mt5setup.exe; exit 1; }
    timeout 300 $WGET -O MicrosoftEdgeWebview2Setup.exe "$URL_WEBVIEW" ||
        { echo "could not fetch WebView2: $URL_WEBVIEW" >&2; rm -f MicrosoftEdgeWebview2Setup.exe; exit 1; }

    # Set environment to Windows 10
    winecfg -v=win11

    # Install WebView2
    wine MicrosoftEdgeWebview2Setup.exe /silent /install
    settle_wine 120

    # `mt5setup.exe` returns **1 on success**, measured, so the check below
    # tests for the installed binary and never its exit status.
    wine mt5setup.exe /auto /path:"C:\Metatrader-5"
    wait_for_install "$MT5_EXE" "${MT5_ARTIFACT_WAIT:-600}" ||
        echo "the MT5 install never settled; continuing to the size check" >&2
    settle_wine 60

    # Ask the terminal not to self-update, before any launch, so it does not
    # move to a build newer than the pinned MetaTrader5 Python library
    # (5.0.5640 on PyPI).
    #
    # **Kept because it is harmless, not because it works.** It did not prevent
    # the 2026-09-29 self-update - see the note above. MetaQuotes does not
    # document these values, so `2` may not mean what this assumes, or updates
    # may simply not be refusable. The defences that are known to work are
    # downstream of the update, not in front of it: `ensure_algo_ini.py` before
    # each launch and `POST /api/v1/terminal/algo-trading` for a terminal
    # already up.
    MT5_CFG_DIR="/opt/wineprefix/drive_c/Metatrader-5/Config"
    mkdir -p "$MT5_CFG_DIR"
    { printf '\xFF\xFE'; printf '[LiveUpdate]\r\nLiveUpdateMode=2\r\n' | iconv -f UTF-8 -t UTF-16LE; } > "$MT5_CFG_DIR/terminal.ini"
    { printf '\xFF\xFE'; printf '[Experts]\r\nEnabled=1\r\n' | iconv -f UTF-8 -t UTF-16LE; } > "$MT5_CFG_DIR/common.ini"
    echo "LiveUpdate disabled and algo trading enabled."

    # **Fail when no terminal was installed.** Neither installer's exit status
    # says whether it worked, so without this a 403, a killed child or a stub
    # publishes a green image whose prefix has no terminal - the exact state
    # the live image shipped in.
    INSTALLED_BYTES=$(stat -c '%s' "$MT5_EXE" 2>/dev/null || echo 0)
    if [ "$INSTALLED_BYTES" -lt "$MT5_MIN_BYTES" ]; then
        echo "the installer produced no usable terminal ($INSTALLED_BYTES bytes)" >&2
        # supervisord restarts this script, so back off: a tight loop would
        # re-download the installer every few seconds.
        sleep "${MT5_INSTALL_BACKOFF:-30}"
        exit 1
    fi
    JUST_INSTALLED=1

    # Clean up
    rm -f mt5setup.exe MicrosoftEdgeWebview2Setup.exe mt5setup.exe.* MicrosoftEdgeWebview2Setup.exe.*
else
    echo "MetaTrader 5 already installed."
fi

# Run MT5 (Skip if in BUILD_MODE)
if [ "$BUILD_MODE" = "1" ]; then
    echo "Metatrader 5 installed successfully (Build Mode). Skipping launch."
    exit 0
fi

# Keep MT5 alive — restart it whenever it exits so the VNC auto-login
# script has time to type credentials into the GUI. On Wine 10.0, MT5
# exits immediately if no server is configured; the auto-login process
# needs the terminal open to enter login details via VNC.
LOGIN_MARKER="/tmp/login_complete"

# Once at start too, not only before this loop's own launches: the API calls
# `mt5.initialize(MT5_PATH)`, which starts the terminal straight from disk, and
# `terminal_running` then sends the loop to sleep without ever restoring. This
# narrows that window; it does not close it.
restore_proven_terminal

# Is a terminal already up? MT5 refuses a second instance on the same portable
# data directory and **exits 0 immediately** when it finds one - which is
# indistinguishable, to the loop below, from a clean shutdown.
#
# That cost a day of trading. On 2026-09-11 one launch exited before login, the
# loop relaunched into an instance that was still alive, and every relaunch from
# then on exited 0 at once: **11,945 restarts over eighteen hours**, about
# eleven a minute. The terminal itself was fine the whole time - one process,
# PID 240, serving quotes - but the GUI the VNC auto-login types into was
# replaced every five seconds, so Ctrl+E never landed, AutoTrading stayed off,
# and **171 orders were rejected with nothing filled**.
#
# `pgrep -f` rather than a PID file: a PID file records what this script
# started, and the process that matters may have been started by a previous
# incarnation of it.
terminal_running() {
    pgrep -f 'terminal64.exe' >/dev/null 2>&1
}


while true; do
    if terminal_running; then
        # Do not launch a second one. Wait for the one that exists to go away,
        # which is the only event that should cause a launch.
        sleep 5
        continue
    fi

    # **Before every launch, not once at install.** `common.ini` carries the persistent
    # AutoTrading switch, MT5 rewrites that file when it exits, and a terminal that exits
    # with the switch off leaves it off for every launch afterwards. On 2026-09-24 that
    # refused every order with retcode 10027 until somebody pressed Ctrl+E by hand.
    #
    # Here rather than above the loop because this loop relaunches after a crash, and a
    # crash is one of the ways the file ends up saying Enabled=0.
    #
    # Safe to run now and only now: the branch above guarantees no terminal is up, and
    # editing the file under a running terminal would be overwritten on its exit.
    #
    # Never fatal. The script is surgical - it changes one value in place and writes
    # atomically, because this file also holds the encrypted account credentials - but a
    # terminal that starts with AutoTrading off can be fixed through the API, and one that
    # never starts cannot.
    python3 /root/ensure_algo_ini.py \
        /opt/wineprefix/drive_c/Metatrader-5/Config/common.ini || \
        echo "could not assert AutoTrading in common.ini - launching anyway"

    # Restore then snapshot, in that order, so the candidate is whatever is
    # actually about to run.
    restore_proven_terminal
    snapshot_candidate
    # Cleared per launch, not per container: a marker that outlives the run it
    # describes is exactly as stale as the login one.
    rm -f "$IPC_MARKER" 2>/dev/null || true

    echo "Launching MetaTrader 5..."
    LAUNCHED_AT=$(date +%s)
    wine "$MT5_EXE" /portable
    EXIT_CODE=$?
    RAN_FOR=$(( $(date +%s) - LAUNCHED_AT ))

    # **Proved by answering, not by staying up.** The binding returning is the
    # property 6204 broke while the GUI ran for hours, so promotion needs the
    # API's marker too. What gets pinned is the pre-launch snapshot, never the
    # file on disk now - an update rewrites that before exiting.
    if [ -f "$LOGIN_MARKER" ] && [ -s "$IPC_MARKER" ] && [ "$RAN_FOR" -ge 300 ]; then
        promote_candidate
    fi
    JUST_INSTALLED=0

    # A launch that returns in under a few seconds did not run a terminal - it
    # found one. Said out loud, because a silent fast loop is what made the
    # original fault invisible in a log nobody reads at eleven lines a minute.
    if terminal_running; then
        echo "MT5 exited (code $EXIT_CODE) but a terminal is still running — not relaunching."
        sleep 5
        continue
    fi

    # If auto-login has completed and MT5 exits, it's a real crash — still restart
    if [ -f "$LOGIN_MARKER" ]; then
        echo "MT5 exited (code $EXIT_CODE) after login — restarting in 5s..."
        sleep 5
    else
        echo "MT5 exited (code $EXIT_CODE) before login — restarting in 2s..."
        sleep 2
    fi
done