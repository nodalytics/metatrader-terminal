#!/bin/bash
# Says what a terminal that is up but unreachable is actually doing. Run by the
# auto-login wrapper when it gives up, and by hand at any time.
#
# An `IPC timeout` alone cannot tell a dead terminal from a live one whose GUI
# never laid out, and the two call for opposite fixes. Three facts separate them,
# and each has a trap:
#
#   - **The process.** `pgrep -f`, never `ps -eo comm`: wine's Windows processes
#     do not appear under their exe name in `comm`, so `comm` reports a running
#     terminal as absent. That misreading cost an afternoon on 2026-12-15.
#   - **The windows.** Build 6411 under wine 12.0-rc2 creates its windows and
#     never gives them geometry - 174 of them at 1x1, no frame anywhere near the
#     root's size. Startup never finishes, so the terminal dials no broker and
#     serves no IPC while looking perfectly alive.
#   - **The sockets.** No ESTABLISHED connection means it never reached a broker,
#     which separates "cannot log in" from "logged in and refused".

DISPLAY=${DISPLAY:-:0}
MT5_LOG_DIR=${MT5_LOG_DIR:-/opt/wineprefix/drive_c/Metatrader-5/logs}

echo "terminal state:"

pid=$(pgrep -f 'terminal64.exe' | head -1)
if [ -n "$pid" ]; then
    up=$(ps -o etimes= -p "$pid" 2>/dev/null | tr -d ' ')
    echo "  process: pid $pid, up ${up:-?}s"
else
    echo "  process: NO terminal64.exe (pgrep -f)"
fi

if command -v xwininfo >/dev/null 2>&1; then
    tree=$(DISPLAY="$DISPLAY" timeout 20 xwininfo -root -tree 2>/dev/null)
    root=$(DISPLAY="$DISPLAY" timeout 20 xwininfo -root 2>/dev/null |
        awk '/Width:/{w=$2} /Height:/{h=$2} END{print w"x"h}')
    total=$(printf '%s\n' "$tree" | grep -c 'terminal64.exe')
    tiny=$(printf '%s\n' "$tree" | grep 'terminal64.exe' | grep -c ' 1x1')
    biggest=$(printf '%s\n' "$tree" | grep -oE ' [0-9]+x[0-9]+\+' |
        tr -d ' +' | awk -F x '{if ($1*$2 > m) {m = $1*$2; s = $0}} END {print s}')
    echo "  windows: ${total:-0} terminal windows, ${tiny:-0} at 1x1, largest ${biggest:-none}, root ${root:-?}"
    case "$total" in 0) ;; *)
        # A terminal whose largest window is a panel has no main frame: the GUI
        # never laid out. Named here so the log says it, not the reader.
        printf '%s\n' "$biggest" | awk -F x '$1 < 400 || $2 < 300 {
            print "  verdict: no main window - the GUI never laid out, so startup never finished" }'
        ;;
    esac
else
    echo "  windows: xwininfo not installed"
fi

est=$( (ss -tn 2>/dev/null || netstat -tn 2>/dev/null) | grep -ci estab)
echo "  broker: ${est:-0} established TCP connection(s)"

# An IPC timeout is a connection fault, not a version fault: build 6411 and
# package 5.0.6231 talk fine once the terminal has a broker. A prefix that never
# registered the broker's server attempts nothing and logs nothing, so the
# journal's sync line is what separates "no broker" from "wedged".
build=$(ls -t "$MT5_LOG_DIR"/*.log 2>/dev/null | head -1 | xargs -r -I{} sh -c \
    'iconv -f UTF-16LE -t UTF-8 "{}" 2>/dev/null | grep -oE "build [0-9]+ started" | tail -1' |
    grep -oE '[0-9]+')
pkg=$(timeout 90 wine python -c 'import MetaTrader5 as m; print(m.__version__)' 2>/dev/null |
    tr -d '\r' | tail -1)
echo "  versions: terminal build ${build:-?}, python package ${pkg:-?}"
synced=$(ls -t "$MT5_LOG_DIR"/*.log 2>/dev/null | head -1 | xargs -r -I{} sh -c \
    'iconv -f UTF-16LE -t UTF-8 "{}" 2>/dev/null | grep -ci "synchronized with"')
if [ "${synced:-0}" -eq 0 ]; then
    echo "  verdict: no broker sync in the journal - this prefix probably has no server registered."
    echo "           Register it in the GUI over VNC: File > Open an Account, find the company,"
    echo "           pick the entity that owns your server. Only the GUI can do this."
fi

journal=$(ls -t "$MT5_LOG_DIR"/*.log 2>/dev/null | head -1)
if [ -n "$journal" ]; then
    echo "  journal tail ($journal):"
    iconv -f UTF-16LE -t UTF-8 "$journal" 2>/dev/null | tail -3 | sed 's/^/    /'
fi
