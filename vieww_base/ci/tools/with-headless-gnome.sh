#!/usr/bin/env bash
# Run a command inside a private, headless GNOME Shell (a real Wayland
# compositor with no screen), so real-window tests can run on a machine
# nobody is logged in to: a self-hosted runner started as a service.
#
#   ci/tools/with-headless-gnome.sh cargo test -p vieww-platform-winit --test wait_loop
#
# Why this and not Xvfb
# ---------------------
# Xvfb is an X server with no GPU path and no trackpad. This is the
# compositor the machine's own desktop runs (mutter), so a window opened in
# it goes through winit's Wayland backend and the real Vulkan WSI, and
# `ci/tools/mutter-input.py` can send it the events a wheel and a trackpad
# send — including the finger lifting, which X cannot express at all.
#
# What it touches
# ---------------
# Nothing of the user's. The shell gets a throw-away XDG_RUNTIME_DIR,
# XDG_CONFIG_HOME, XDG_DATA_HOME, XDG_CACHE_HOME and XDG_STATE_HOME and its
# own session bus (dbus-run-session), so it reads no settings, accounts or
# keyrings and writes none. Everything it starts dies with the bus, and the
# directory is removed on the way out. It needs no root and installs nothing:
# it uses gnome-shell, dbus-run-session and python3-gi, and says which is
# missing if one is.
#
# Environment
#   VIEWW_HEADLESS_SIZE   virtual monitor, WIDTHxHEIGHT (default 1440x900)
#   VIEWW_HEADLESS_KEEP   set to keep the directory (and the shell's log)

set -u

for tool in gnome-shell dbus-run-session; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        echo "with-headless-gnome: '$tool' is not installed; cannot start a headless session" >&2
        exit 77
    fi
done
if [ "$#" -eq 0 ]; then
    echo "usage: with-headless-gnome.sh COMMAND [ARGS...]" >&2
    exit 64
fi

size="${VIEWW_HEADLESS_SIZE:-1440x900}"
root="$(mktemp -d "${TMPDIR:-/tmp}/vieww-headless.XXXXXX")"
chmod 700 "$root"
mkdir -p "$root/config" "$root/data" "$root/cache" "$root/state"

cleanup() {
    # FUSE mounts the portals leave behind keep `rm` from finishing.
    for mount in "$root/doc" "$root/gvfs"; do
        if mountpoint -q "$mount" 2>/dev/null; then
            fusermount -u "$mount" 2>/dev/null || fusermount3 -u "$mount" 2>/dev/null || true
        fi
    done
    if [ -z "${VIEWW_HEADLESS_KEEP:-}" ]; then
        rm -rf "$root" 2>/dev/null || true
    else
        echo "with-headless-gnome: kept $root" >&2
    fi
}
trap cleanup EXIT

export XDG_RUNTIME_DIR="$root"
export XDG_CONFIG_HOME="$root/config"
export XDG_DATA_HOME="$root/data"
export XDG_CACHE_HOME="$root/cache"
export XDG_STATE_HOME="$root/state"
export XDG_SESSION_TYPE=wayland
# An X server is not what this is for: a window must take the Wayland path.
unset DISPLAY
export VIEWW_HEADLESS_SIZE="$size"

# The inner script runs on the private bus. It starts the shell, waits for
# its Wayland socket, runs the command and reports the command's status.
# shellcheck disable=SC2016
inner='
# A new profile is greeted: a "welcome" dialog comes up some seconds in, over
# the window, and takes the pointer and the keyboard from it. This profile has
# been welcomed.
if command -v gsettings >/dev/null 2>&1; then
    gsettings set org.gnome.shell welcome-dialog-last-shown-version 9999 2>/dev/null || true
fi
gnome-shell --headless --virtual-monitor "$VIEWW_HEADLESS_SIZE" > "$XDG_RUNTIME_DIR/shell.log" 2>&1 &
shell=$!
socket=""
for _ in $(seq 1 150); do
    for candidate in "$XDG_RUNTIME_DIR"/wayland-*; do
        case "$candidate" in *.lock) continue ;; esac
        if [ -S "$candidate" ]; then socket="$(basename "$candidate")"; fi
    done
    if [ -n "$socket" ]; then break; fi
    if ! kill -0 "$shell" 2>/dev/null; then break; fi
    sleep 0.2
done
if [ -z "$socket" ]; then
    echo "with-headless-gnome: the shell did not come up; its log follows" >&2
    tail -40 "$XDG_RUNTIME_DIR/shell.log" >&2
    kill "$shell" 2>/dev/null
    exit 78
fi
export WAYLAND_DISPLAY="$socket"
# Give the shell a moment to finish starting (its own overview animation).
sleep 2
echo "with-headless-gnome: $(gnome-shell --version), WAYLAND_DISPLAY=$WAYLAND_DISPLAY, monitor $VIEWW_HEADLESS_SIZE" >&2
"$@"
status=$?
kill "$shell" 2>/dev/null
wait "$shell" 2>/dev/null
exit $status
'

dbus-run-session -- bash -c "$inner" with-headless-gnome "$@"
