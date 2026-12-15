#!/bin/bash
# Sourced by run-mt5.sh. Logs the terminal in through a startup config rather
# than the GUI: under Wine 12.0-rc2 build 6410's Login dialog renders black, so
# VNC typing cannot drive it. `/config:` with `[Common] Login/Password/Server`
# logged a Deriv demo in and `/health` read connected on 2026-12-15.

# The file holds the trading password. Mode 600, root-owned, never printed.
MT5_LOGIN_INI=${MT5_LOGIN_INI:-/opt/wineprefix/drive_c/login.ini}
MT5_LOGIN_INI_WIN=${MT5_LOGIN_INI_WIN:-'C:\login.ini'}
MT5_LOGIN_INI_TTL=${MT5_LOGIN_INI_TTL:-90}
MT5_LOG_DIR=${MT5_LOG_DIR:-/opt/wineprefix/drive_c/Metatrader-5/logs}

remove_login_ini() {
    rm -f "$MT5_LOGIN_INI" "$MT5_LOGIN_INI.tmp" 2>/dev/null || true
}

# Returns 1, and writes nothing, when the env cannot log anything in: the
# image's default MT5_LOGIN is 0. A CR or LF in a value would end its line.
write_login_ini() {
    local login="${MT5_LOGIN:-}" password="${MT5_PASSWORD:-}" server="${MT5_SERVER:-}"
    remove_login_ini
    case "$login" in '' | 0 | *[!0-9]*) return 1 ;; esac
    [ -n "$password" ] && [ -n "$server" ] || return 1
    case "$password$server" in *$'\r'* | *$'\n'*)
        echo "MT5_PASSWORD or MT5_SERVER contains a line break - not writing a login config" >&2
        return 1 ;;
    esac
    # umask before the file exists, so it is never readable by anyone else.
    (
        umask 077
        printf '[Common]\r\nLogin=%s\r\nPassword=%s\r\nServer=%s\r\nNewsEnable=0\r\n' \
            "$login" "$password" "$server" > "$MT5_LOGIN_INI.tmp"
    ) || { remove_login_ini; return 1; }
    chmod 600 "$MT5_LOGIN_INI.tmp" && mv -f "$MT5_LOGIN_INI.tmp" "$MT5_LOGIN_INI" ||
        { remove_login_ini; return 1; }
}

# The journal is UTF-16LE and one file per day, so a login from an earlier
# launch is already in it: callers compare against a count taken before launch.
# "authorized on" is MT5's login line; "terminal synchronized" is the line seen
# on the terminal host. A failed login logs "authorization ... failed".
login_lines() {
    local f n=0 c
    for f in "$MT5_LOG_DIR"/*.log; do
        [ -f "$f" ] || continue
        c=$(iconv -f UTF-16LE -t UTF-8 "$f" 2>/dev/null |
            grep -acE "authorized on|terminal synchronized")
        n=$((n + ${c:-0}))
    done
    echo "$n"
}

# Deletes the config once a login line newer than `$2` appears, after
# MT5_LOGIN_INI_TTL seconds, or when the launch `$1` has exited and no
# terminal is left running - whichever is first. `wine` can return while the
# terminal lives on, so its exit alone is not the terminal's.
expire_login_ini() {
    local pid="$1" before="${2:-0}" waited=0
    while [ "$waited" -lt "$MT5_LOGIN_INI_TTL" ]; do
        [ "$(login_lines)" -gt "$before" ] && break
        if [ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null &&
            ! pgrep -f 'terminal64.exe' >/dev/null 2>&1; then
            break
        fi
        sleep 2
        waited=$((waited + 2))
    done
    remove_login_ini
}
