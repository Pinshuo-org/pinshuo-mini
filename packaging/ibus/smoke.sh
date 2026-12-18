#!/bin/bash
# Check whether the installed IBus engine really starts: start ibus-daemon in a one-off D-Bus session, then start the engine the way the component file does (--ibus),
# it must keep running (killed by timeout, exit code 124), and must not report "layout mismatch". The engine is a hand-written libibus FFI, and checks the size of IBusEngine at startup,
# which shows up here when the distribution's ibus version differs from 1.5.35. Run it in a container (after packaging, both the engine and ibus are installed).
#
#   packaging/ibus/smoke.sh /path/to/ibus-engine-pinshuo-mini
set -euo pipefail
engine=${1:?usage: $0 ENGINE}
export HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
chmod 700 "$XDG_RUNTIME_DIR"
export PINSHUO_MINI_GATEWAY=unix:$XDG_RUNTIME_DIR/gw.sock
[ -s /etc/machine-id ] || dbus-uuidgen --ensure
ibus version || true
ENGINE=$engine LOG=$HOME/engine.log dbus-run-session -- bash -c '
    ibus-daemon --replace --panel disable --xim=false >"$HOME/daemon.log" 2>&1 &
    sleep 3
    rc=0; timeout 5 "$ENGINE" --ibus >"$LOG" 2>&1 || rc=$?
    echo "engine exit code: $rc (124 = still running when stopped)"
    echo "--- engine log"; cat "$LOG"; echo "--- daemon log"; tail -5 "$HOME/daemon.log"
    [ "$rc" = 124 ]
' && echo "PASS engine starts under ibus-daemon" || { echo "FAIL engine did not stay running"; exit 1; }
