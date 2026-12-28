#!/usr/bin/env python3
"""Send real pointer, wheel and trackpad events through mutter.

    python3 ci/tools/mutter-input.py STEP [STEP...]

For the real-window tests that have to know what a wheel notch or a
two-finger swipe does when it arrives the way a person's does: from the
compositor, over Wayland, into winit. It speaks mutter's own remote-desktop
D-Bus interface (the one GNOME's remote login uses), so it needs no root, no
uinput and no extra packages beyond python3-gi, and it works in the headless
session `ci/tools/with-headless-gnome.sh` starts.

Steps, run in order:

    sleep:MS              wait
    key:KEYSYM            press and release a key (0xff1b is Escape)
    home                  pin the pointer to the monitor's top-left corner
                          (GNOME's hot corner: it opens the overview)
    far                   pin the pointer to the bottom-right corner
    move:DX,DY            move the pointer (pixels, relative)
    seek:DX,DY,FILE       leave the overview, go to the far corner and move by
                          DX,DY, again and again until FILE exists (the window
                          makes it when it hears the pointer) or ten tries.
                          One session throughout: a session that ends takes its
                          mouse with it, and the window's pointer too
    click                 press and release the left button
    wheel:AXIS,STEPS      a mouse wheel: AXIS is v or h, STEPS notches (signed)
    scroll:DX,DY          one trackpad scroll sample (pixels, two fingers)
    lift                  the fingers leave the trackpad
    swipe:DX,DY,N,MS      N scroll samples of DX,DY, MS apart (then nothing:
                          add `lift` to lift)
    mark:NAME             print "MARK NAME <wall clock in ms>" for the test

Every step that sends something also prints its own MARK line, so a test can
line the events up with the frames it drew.

Exit status: 0 done, 3 the interface is not there (not a mutter session).
"""

import os
import sys
import time

FINISH = 1
SOURCE_WHEEL = 2
SOURCE_FINGER = 4
BTN_LEFT = 272


def now_ms():
    return int(time.time() * 1000)


def mark(name):
    print(f"MARK {name} {now_ms()}", flush=True)


def main(steps):
    try:
        import gi

        gi.require_version("Gio", "2.0")
        from gi.repository import Gio, GLib
    except Exception as error:  # noqa: BLE001 - say what is missing
        print(f"mutter-input: python3-gi is not usable: {error}", file=sys.stderr)
        return 3

    name = "org.gnome.Mutter.RemoteDesktop"
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        desktop = Gio.DBusProxy.new_sync(
            bus, Gio.DBusProxyFlags.NONE, None, name, "/org/gnome/Mutter/RemoteDesktop", name, None
        )
        (path,) = desktop.call_sync("CreateSession", None, Gio.DBusCallFlags.NONE, -1, None).unpack()
        session = Gio.DBusProxy.new_sync(
            bus, Gio.DBusProxyFlags.NONE, None, name, path, name + ".Session", None
        )
        session.call_sync("Start", None, Gio.DBusCallFlags.NONE, -1, None)
    except Exception as error:  # noqa: BLE001 - not a mutter session
        print(f"mutter-input: no remote-desktop interface on this session bus: {error}", file=sys.stderr)
        return 3

    def send(method, signature, *values):
        session.call_sync(method, GLib.Variant(signature, values), Gio.DBusCallFlags.NONE, -1, None)

    for step in steps:
        verb, _, rest = step.partition(":")
        if verb == "sleep":
            time.sleep(int(rest) / 1000.0)
        elif verb == "mark":
            mark(rest)
        elif verb == "key":
            keysym = int(rest, 0)
            send("NotifyKeyboardKeysym", "(ub)", keysym, True)
            send("NotifyKeyboardKeysym", "(ub)", keysym, False)
            mark("key")
        elif verb in ("home", "far"):
            toward = -4000.0 if verb == "home" else 4000.0
            for _ in range(8):
                send("NotifyPointerMotionRelative", "(dd)", toward, toward)
                time.sleep(0.01)
            mark(verb)
        elif verb == "move":
            dx, dy = (float(v) for v in rest.split(","))
            # In strides: a single huge jump is clamped by some pointer
            # acceleration paths, and a real hand does not teleport either.
            strides = max(1, int(max(abs(dx), abs(dy)) // 40))
            for _ in range(strides):
                send("NotifyPointerMotionRelative", "(dd)", dx / strides, dy / strides)
                time.sleep(0.004)
            mark("move")
        elif verb == "seek":
            dx, dy, file = rest.split(",", 2)
            for _ in range(10):
                if os.path.exists(file):
                    break
                send("NotifyKeyboardKeysym", "(ub)", 0xFF1B, True)
                send("NotifyKeyboardKeysym", "(ub)", 0xFF1B, False)
                time.sleep(0.9)
                for _ in range(8):
                    send("NotifyPointerMotionRelative", "(dd)", 4000.0, 4000.0)
                    time.sleep(0.01)
                for _ in range(20):
                    send("NotifyPointerMotionRelative", "(dd)", float(dx) / 20, float(dy) / 20)
                    time.sleep(0.004)
                time.sleep(0.6)
            else:
                print(f"mutter-input: the window never heard the pointer ({file})", file=sys.stderr)
                return 4
            mark("seek")
        elif verb == "click":
            send("NotifyPointerButton", "(ib)", BTN_LEFT, True)
            time.sleep(0.03)
            send("NotifyPointerButton", "(ib)", BTN_LEFT, False)
            mark("click")
        elif verb == "wheel":
            axis, count = rest.split(",")
            mark("wheel")
            send("NotifyPointerAxisDiscrete", "(ui)", 1 if axis == "h" else 0, int(count))
        elif verb == "scroll":
            dx, dy = (float(v) for v in rest.split(","))
            send("NotifyPointerAxis", "(ddu)", dx, dy, SOURCE_FINGER)
        elif verb == "swipe":
            dx, dy, count, gap = rest.split(",")
            mark("swipe")
            for _ in range(int(count)):
                send("NotifyPointerAxis", "(ddu)", float(dx), float(dy), SOURCE_FINGER)
                time.sleep(int(gap) / 1000.0)
            mark("swiped")
        elif verb == "lift":
            send("NotifyPointerAxis", "(ddu)", 0.0, 0.0, SOURCE_FINGER | FINISH)
            mark("lift")
        else:
            print(f"mutter-input: unknown step {step!r}", file=sys.stderr)
            return 64

    try:
        session.call_sync("Stop", None, Gio.DBusCallFlags.NONE, -1, None)
    except Exception:  # noqa: BLE001 - the session is going away anyway
        pass
    mark("done")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
