# Build stage for easy-novnc
FROM golang:1.14-buster AS novnc-build
WORKDIR /src
RUN go mod init build && \
    go get github.com/geek1011/easy-novnc@v1.1.0 && \
    go build -o /bin/easy-novnc github.com/geek1011/easy-novnc

# Build stage. Flattened into a single layer at the bottom of this file.
FROM docker.io/tobix/pywine:3.13 AS build

# ----------------------------------------------------------------------------------------------
LABEL org.opencontainers.image.source=https://github.com/nodalytics/metatrader-terminal
LABEL org.opencontainers.image.description="MetaTrader 5 Terminal (with API)"
# ----------------------------------------------------------------------------------------------

# Environment Configurations
ENV HOME=/root \
    DISPLAY=:0 \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=18812 \
    VNC_DESKTOP_NAME="MetaTrader 5" \
    VNC_GEOMETRY=1280x800 \
    DRIVE_C=${WINEPREFIX}/drive_c \
    STOPSIGNAL=SIGRTMIN+3

# MT5 Account Details (Provide at runtime)
ENV MT5_LOGIN=0 \
    MT5_SERVER='' \
    MT5_REQUIRE_ALGO=1 \
    VNC_USER=mt5_user \
    VNC_PASSWORD=password

# **trixie, because WineHQ publishes nothing past 10.0 for bullseye** and MT5
# build 6410 needs newer (layer 1). `pywine:3.9` was bullseye, EOL, and built
# only through an `archive.debian.org` override; `3.13` is trixie on the live
# mirror, so the override and its unpatched packages are gone.
RUN apt-get -o Acquire::Retries=3 update && \
    apt-get install -y --no-install-recommends \
    openbox \
    tigervnc-standalone-server \
    supervisor \
    gosu \
    lxterminal \
    nano \
    openssh-client \
    rsync \
    xdg-utils \
    htop \
    procps \
    x11-utils \
    tar \
    xzip \
    gzip \
    bzip2 \
    zip \
    unzip \
    wget \
    xvfb \
    libnss3 \
    nginx-light \
    apache2-utils && \
    mkdir -p /usr/share/desktop-directories && \
    apt-get clean && \
    rm -rf /var/lib/apt/lists/*

# Copy easy-novnc binary from build stage
COPY --from=novnc-build /bin/easy-novnc /usr/local/bin/

# Copy configuration files
COPY assets/menu.xml /etc/xdg/openbox/

WORKDIR ${HOME}

# Layer 1: Wine 12.0-rc2 over the base's 10.0, before the terminal is installed.
# MT5 build 6410 (LiveUpdate 2026-12-13) stops at startup under Wine 10.0 with
# "A debugger has been found running in your system", so the binding never
# connects (-10003); deleting the AeDebug `Debugger` value alone did not fix it.
# Measured 2026-12-15: the same 121,120,528-byte terminal64.exe starts on
# 12.0-rc2 with win11 and that value deleted. Forum reports put the floor at
# Wine 11.7; WineHQ's stable 11.0 is below it, so devel, pinned exactly.
ARG WINE_DEVEL_VERSION=12.0~rc2~trixie-1
# winehq-devel's dependencies are exact-version, so pinning it pins the rest.
# The base's wine-stable is purged so the flatten below can drop it.
RUN apt-get -o Acquire::Retries=3 update && \
    DEBIAN_FRONTEND=noninteractive apt-get install -y \
        "winehq-devel=${WINE_DEVEL_VERSION}" && \
    dpkg-query -W -f '${binary:Package}\n' 'wine*-stable*' 2>/dev/null | \
        xargs -r apt-get purge -y && \
    apt-get clean && rm -rf /var/lib/apt/lists/* && \
    wine --version | grep -qx 'wine-12.0-rc2' && \
    winecfg -v=win11 && \
    for k in 'HKLM\Software\Microsoft\Windows NT\CurrentVersion\AeDebug' \
             'HKLM\Software\Wow6432Node\Microsoft\Windows NT\CurrentVersion\AeDebug'; do \
        wine reg delete "$k" /v Debugger /f >/dev/null 2>&1 || true; \
        wine reg add "$k" /v Auto /t REG_SZ /d 0 /f; \
    done && \
    { wineserver -k 2>/dev/null || true; }

# Layer 2: Install the MT5 terminal under that Wine
# `run-mt5.sh` reads `MT5_SETUP_URL` to choose the installer, but the install
# happens *here*, at build time, so without an ARG the variable could never
# reach it and the pin it documents was unreachable for an image build. Empty
# by default, which leaves the script's own fallback to the current installer.
ARG MT5_SETUP_URL=""

# **Bounded, and the suspect named here was wrong.** Builds died on the
# six-hour ceiling, blamed on `wine mt5setup.exe` awaiting a window `xvfb`
# cannot click. Measured 2026-12-13: that installer returns (rc=1 is its
# success) and `wineserver -w` is the hang, held by the EdgeUpdate that
# WebView2 leaves resident. `settle_wine` waits for the artifact instead.
#
# An install that cannot finish is a build that cannot finish, and a six-hour
# cancellation tells you nothing while blocking every deploy behind it. This
# fails in minutes and says what to try instead.
ARG MT5_INSTALL_TIMEOUT=2400
COPY assets/run-mt5.sh /tmp/run-mt5.sh
RUN chmod +x /tmp/run-mt5.sh && \
    { BUILD_MODE=1 MT5_SETUP_URL="${MT5_SETUP_URL}" \
        timeout --kill-after=60 "${MT5_INSTALL_TIMEOUT}" \
        xvfb-run /tmp/run-mt5.sh; } || \
    { s=$?; \
      if [ "$s" = 124 ] || [ "$s" = 137 ]; then \
        echo "" >&2; \
        echo "MT5 install exceeded ${MT5_INSTALL_TIMEOUT}s and was killed." >&2; \
        echo "If this is still a wineserver wait, settle_wine is not in use -" >&2; \
        echo "the installer itself returns, so suspect the wait before the setup." >&2; \
        echo "MT5_SETUP_URL needs a *versioned* installer; the default path" >&2; \
        echo "serves latest only, so leaving it empty cannot select a build." >&2; \
        echo "A longer wait is not the fix; raise MT5_INSTALL_TIMEOUT only if a" >&2; \
        echo "healthy install genuinely needs more than ${MT5_INSTALL_TIMEOUT}s here." >&2; \
      fi; \
      exit "$s"; }

# Layer 3: Install Python dependencies under the same Wine
COPY assets/requirements.txt /tmp/requirements.txt
COPY api/requirements.txt /tmp/api-requirements.txt
RUN wine pip install --no-cache-dir wheel && \
    wine pip install --no-cache-dir -r /tmp/requirements.txt && \
    wine pip install --no-cache-dir -r /tmp/api-requirements.txt && \
    wine pip install --no-cache-dir "cryptography<41"

# Layer 4: Copy everything else (changes frequently, but rebuild is instant)
COPY assets .
COPY api /root/api
COPY assets/supervisord.conf /etc/supervisord.conf
RUN mkdir -p ${HOME}/Desktop && \
    cp metatrader.desktop ${HOME}/Desktop/ && \
    cp metatrader.desktop /usr/share/applications/ && \
    chmod +x run-server.sh xtigervnc.sh easy-novnc.sh run-mt5.sh vnc-auth.sh entrypoint.sh auto_login_wrapper.sh

# EXPOSE 5900
EXPOSE 6901 8000

CMD ["/root/entrypoint.sh"]

# ----------------------------------------------------------------------------
# Flatten
# ----------------------------------------------------------------------------
# **Wine is installed twice and only one copy is reachable.** The base ships
# Wine 10.0 in `/opt/wine-stable`; layer 1 purges it and installs 12.0-rc2 in
# `/opt/wine-devel`. Docker layers are additive, so the purged files stay in
# the lower layer for the life of the image. Under the 3.9 base (7.0 then 10.0)
# that was 9.41GB, 1.84GB of it the superseded Wine; CI's "where the bytes are"
# step prints the figures for this base.
#
# BuildKit has no `--squash`, so the supported way to drop what a later layer
# overwrote is to copy the finished filesystem into a fresh image. Everything
# that is metadata rather than files - env, workdir, entrypoint, ports - is
# inherited through the chain and therefore has to be restated here, including
# the base's own: `ENTRYPOINT ["/tini", "--"]` and `WINEPREFIX`, which
# `DRIVE_C` is derived from.
#
# The cost is pull caching: one layer means a changed file re-pulls the whole
# image. That is already close to the truth - the layers that change are the
# API copy at the end, and the 9.4GB below them is pulled in full whenever the
# base or Wine moves.
FROM scratch

COPY --from=build / /

LABEL org.opencontainers.image.source=https://github.com/nodalytics/metatrader-terminal
LABEL org.opencontainers.image.description="MetaTrader 5 Terminal (with API)"

# Restated from the chain, because `scratch` inherits nothing. `PATH`,
# `WINEDEBUG` and `WINEPREFIX` come from the base image; the rest from above.
ENV PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    DEBIAN_FRONTEND=noninteractive \
    WINEDEBUG=-all \
    WINEPREFIX=/opt/wineprefix \
    HOME=/root \
    DISPLAY=:0 \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=18812 \
    VNC_DESKTOP_NAME="MetaTrader 5" \
    VNC_GEOMETRY=1280x800 \
    DRIVE_C=/opt/wineprefix/drive_c \
    STOPSIGNAL=SIGRTMIN+3 \
    MT5_LOGIN=0 \
    MT5_SERVER='' \
    MT5_REQUIRE_ALGO=1 \
    VNC_USER=mt5_user \
    VNC_PASSWORD=password

WORKDIR /root
EXPOSE 6901 8000

# `/tini` is the base image's entrypoint and reaps the processes supervisord
# leaves behind. Losing it would leave zombies in a container that runs a
# desktop, a terminal under Wine and an API.
ENTRYPOINT ["/tini", "--"]
CMD ["/root/entrypoint.sh"]
