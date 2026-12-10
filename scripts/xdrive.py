#!/usr/bin/env python3
"""Inject pointer and key events into the X display in $DISPLAY with XTest and
take screenshots. Meant for a nested Xephyr server; see AGENTS.md.

Usage: xdrive.py OUT_DIR STEP...

Steps run in order:
  focus:WINDOW_NAME  give the named window keyboard focus
  resize:W,H         resize the window named by the last focus step
  move:X,Y           move the pointer to root coordinates
  click:BUTTON       press and release a button (1 left, 3 right)
  wheel:1 | wheel:-1 one wheel notch up or down
  key:KEYSYM         press and release a key (Right, space, Escape, a, ...)
  shiftdown, shiftup hold or release Shift for the following steps
  wait:SECONDS       pause
  shot:NAME          save the whole screen as OUT_DIR/NAME.png
"""

import ctypes
import os
import subprocess
import sys
import time

xlib = ctypes.cdll.LoadLibrary("libX11.so.6")
xtest = ctypes.cdll.LoadLibrary("libXtst.so.6")
xlib.XOpenDisplay.restype = ctypes.c_void_p
xlib.XStringToKeysym.restype = ctypes.c_ulong
display = ctypes.c_void_p(xlib.XOpenDisplay(None))
REVERT_TO_PARENT = 2
SETTLE_SECONDS = 0.12


def flush():
    xlib.XFlush(display)
    time.sleep(SETTLE_SECONDS)


def key(keysym, pressed):
    code = xlib.XKeysymToKeycode(
        display, ctypes.c_ulong(xlib.XStringToKeysym(keysym.encode()))
    )
    xtest.XTestFakeKeyEvent(display, code, pressed, 0)
    flush()


def button(number, pressed):
    xtest.XTestFakeButtonEvent(display, number, pressed, 0)


def find_window(window_name):
    info = subprocess.run(
        ["xwininfo", "-name", window_name], capture_output=True, text=True, check=True
    ).stdout
    return ctypes.c_ulong(int(info.split("Window id: ")[1].split()[0], 16))


def focus(window):
    # Xephyr runs without a window manager, so nothing focuses the window.
    xlib.XSetInputFocus(display, window, REVERT_TO_PARENT, 0)
    flush()


def shot(out_dir, name):
    path = os.path.join(out_dir, name)
    subprocess.run(["xwd", "-root", "-out", path + ".xwd"], check=True)
    subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-y", "-i", path + ".xwd", path + ".png"],
        check=True,
    )
    os.remove(path + ".xwd")


def main(out_dir, steps):
    window = None
    for step in steps:
        kind, _, arg = step.partition(":")
        if kind == "focus":
            window = find_window(arg)
            focus(window)
        elif kind == "resize":
            width, height = map(int, arg.split(","))
            xlib.XResizeWindow(display, window, width, height)
            flush()
        elif kind == "move":
            x, y = map(int, arg.split(","))
            xtest.XTestFakeMotionEvent(display, -1, x, y, 0)
            flush()
        elif kind == "click":
            button(int(arg), 1)
            flush()
            button(int(arg), 0)
            flush()
        elif kind == "wheel":
            # X11 reports a notch as press and release of button 4 (up) or 5
            # (down) at the same moment; a pause between them would look like
            # two notches to the app's duplicate filter.
            number = 4 if int(arg) > 0 else 5
            button(number, 1)
            button(number, 0)
            flush()
        elif kind == "key":
            key(arg, 1)
            key(arg, 0)
        elif kind == "shiftdown":
            key("Shift_L", 1)
        elif kind == "shiftup":
            key("Shift_L", 0)
        elif kind == "wait":
            time.sleep(float(arg))
        elif kind == "shot":
            shot(out_dir, arg)
        else:
            sys.exit(f"unknown step: {step}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
