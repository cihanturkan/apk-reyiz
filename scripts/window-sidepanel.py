#!/usr/bin/env python3
"""Tek kompakt sağ şerit: stok Emulator toolbar yerine (ses/kapat/ss + tam ekran)."""
from __future__ import annotations

import datetime as dt
import os
import subprocess
import sys
import threading
import time

EMU_MATCH = "Android Emulator"
PANEL_TITLE = "Emulator"
PANEL_W = 54
LOCK = os.path.expanduser("~/.apk-reyiz/logs/sidepanel.lock")
SHOT_DIR = os.path.expanduser("~/Resimler/APK-Reyiz")
ADB = os.path.expanduser("~/.apk-reyiz/sdk/platform-tools/adb")

XK_Escape = 0xFF1B
XK_F11 = 0xFFC8
GrabModeAsync = 1
KeyPress = 2
LockMask = 2
Mod2Mask = 16


def run(cmd: list[str], timeout: float = 8.0) -> str:
    try:
        out = subprocess.run(
            cmd, check=False, capture_output=True, text=True, timeout=timeout
        )
        return (out.stdout or "") + (out.stderr or "")
    except (FileNotFoundError, subprocess.TimeoutExpired):
        return ""


def adb(*args: str) -> str:
    return run([ADB, *args])


def wmctrl_list() -> list[str]:
    return [ln for ln in run(["wmctrl", "-lG"]).splitlines() if ln.strip()]


def emu_line() -> str | None:
    for ln in wmctrl_list():
        if EMU_MATCH in ln:
            return ln
    return None


def emu_geom() -> tuple[int, int, int, int, str] | None:
    """Gerçek ekran konumu (wmctrl Cinnamon'da yanlış X verebilir)."""
    ln = emu_line()
    if not ln:
        return None
    wid = ln.split()[0]
    info = run(["xwininfo", "-id", wid])
    vals: dict[str, int] = {}
    for key, pat in (
        ("x", "Absolute upper-left X"),
        ("y", "Absolute upper-left Y"),
        ("w", "Width"),
        ("h", "Height"),
    ):
        for row in info.splitlines():
            if pat in row:
                try:
                    vals[key] = int(row.split(":")[-1].strip())
                except ValueError:
                    pass
    if len(vals) == 4:
        return vals["x"], vals["y"], vals["w"], vals["h"], wid
    return None


def _x_unmap(wid_hex: str) -> None:
    try:
        import ctypes
        import ctypes.util

        lib = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11"))
        lib.XOpenDisplay.restype = ctypes.c_void_p
        dpy = lib.XOpenDisplay(None)
        if not dpy:
            return
        wid = int(wid_hex, 16)
        lib.XUnmapWindow(dpy, ctypes.c_ulong(wid))
        lib.XFlush(dpy)
        lib.XCloseDisplay(dpy)
    except Exception:
        run(["wmctrl", "-i", "-r", wid_hex, "-b", "add,hidden"])


def hide_stock_toolbar() -> None:
    """Google Emulator Qt yan şeridini gizle; bizim GTK şerit kalsın."""
    for ln in wmctrl_list():
        if "Android Emulator" in ln:
            continue
        parts = ln.split()
        if len(parts) < 6:
            continue
        wid = parts[0]
        try:
            ww = int(parts[4])
        except ValueError:
            continue
        if ww > 90:
            continue
        cls = run(["xprop", "-id", wid, "WM_CLASS"])
        if "qemu-system" in cls:
            _x_unmap(wid)


def screen_size() -> tuple[int, int]:
    for g in run(["xrandr"]).splitlines():
        if " connected" in g:
            for tok in g.split():
                if "x" in tok and "+" in tok:
                    wh = tok.split("+")[0]
                    a, b = wh.split("x")
                    return int(a), int(b)
    return 1600, 900


def workarea() -> tuple[int, int, int, int]:
    raw = run(["xprop", "-root", "_NET_WORKAREA"])
    nums = []
    for tok in raw.replace(",", " ").split():
        if tok.isdigit() or (tok.startswith("-") and tok[1:].isdigit()):
            nums.append(int(tok))
    if len(nums) >= 4:
        return nums[0], nums[1], nums[2], nums[3]
    sw, sh = screen_size()
    return 0, 0, sw, sh


def is_fullscreen() -> bool:
    geo = emu_geom()
    if not geo:
        return False
    x, y, w, h, _ = geo
    sw, sh = screen_size()
    return w >= sw - 8 and h >= sh - 48 and x <= 8 and y <= 48


def set_mode(mode: str) -> str:
    if not emu_line():
        return "Emülatör yok"
    run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,hidden"])
    if mode == "fullscreen":
        run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,maximized_vert,maximized_horz"])
        run(["wmctrl", "-r", EMU_MATCH, "-b", "add,fullscreen"])
        return "Tam ekran"
    if mode == "maximize":
        x, y, w, h = workarea()
        run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,fullscreen"])
        run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,maximized_vert,maximized_horz"])
        run(
            [
                "wmctrl",
                "-r",
                EMU_MATCH,
                "-e",
                f"0,{x},{y},{max(640, w - PANEL_W - 4)},{h}",
            ]
        )
        return "Tam pencere"
    run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,fullscreen"])
    run(["wmctrl", "-r", EMU_MATCH, "-b", "remove,maximized_vert,maximized_horz"])
    run(["wmctrl", "-r", EMU_MATCH, "-e", "0,80,60,1100,640"])
    return "Pencere"


def power() -> None:
    adb("shell", "input", "keyevent", "26")


def vol(delta: int) -> None:
    adb("shell", "input", "keyevent", "24" if delta > 0 else "25")


def screenshot() -> str:
    os.makedirs(SHOT_DIR, exist_ok=True)
    name = dt.datetime.now().strftime("shot_%Y%m%d_%H%M%S.png")
    path = os.path.join(SHOT_DIR, name)
    try:
        with open(path, "wb") as f:
            p = subprocess.run(
                [ADB, "exec-out", "screencap", "-p"],
                check=False,
                stdout=f,
                stderr=subprocess.DEVNULL,
                timeout=15,
            )
        if p.returncode == 0 and os.path.getsize(path) > 100:
            return path
    except Exception:
        pass
    return ""


def close_emulator() -> None:
    adb("emu", "kill")


class EscGrabber:
    def __init__(self, on_escape, on_f11):
        self.on_escape = on_escape
        self.on_f11 = on_f11
        self._grabbed = False
        self._stop = threading.Event()
        self._lib = None
        self._dpy = None
        self._root = None
        self._esc = 0
        self._f11 = 0
        self._ok = self._init_x()

    def _init_x(self) -> bool:
        try:
            import ctypes
            import ctypes.util

            name = ctypes.util.find_library("X11")
            if not name:
                return False
            lib = ctypes.cdll.LoadLibrary(name)
            lib.XOpenDisplay.restype = ctypes.c_void_p
            lib.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
            lib.XDefaultRootWindow.restype = ctypes.c_ulong
            lib.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
            lib.XKeysymToKeycode.restype = ctypes.c_uint
            dpy = lib.XOpenDisplay(None)
            if not dpy:
                return False
            self._lib = lib
            self._dpy = dpy
            self._root = lib.XDefaultRootWindow(dpy)
            self._esc = lib.XKeysymToKeycode(dpy, XK_Escape)
            self._f11 = lib.XKeysymToKeycode(dpy, XK_F11)
            return True
        except Exception:
            return False

    def _mods(self):
        return (0, LockMask, Mod2Mask, LockMask | Mod2Mask)

    def grab(self, enable: bool) -> None:
        if not self._ok or enable == self._grabbed:
            return
        lib, dpy, root = self._lib, self._dpy, self._root
        for code in (self._esc, self._f11):
            if not code:
                continue
            for m in self._mods():
                if enable:
                    lib.XGrabKey(dpy, code, m, root, True, GrabModeAsync, GrabModeAsync)
                else:
                    lib.XUngrabKey(dpy, code, m, root)
        lib.XFlush(dpy)
        self._grabbed = enable

    def loop(self) -> None:
        if not self._ok:
            return
        import ctypes

        class XKeyEvent(ctypes.Structure):
            _fields_ = [
                ("type", ctypes.c_int),
                ("serial", ctypes.c_ulong),
                ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong),
                ("root", ctypes.c_ulong),
                ("subwindow", ctypes.c_ulong),
                ("time", ctypes.c_ulong),
                ("x", ctypes.c_int),
                ("y", ctypes.c_int),
                ("x_root", ctypes.c_int),
                ("y_root", ctypes.c_int),
                ("state", ctypes.c_uint),
                ("keycode", ctypes.c_uint),
                ("same_screen", ctypes.c_int),
            ]

        class XEvent(ctypes.Union):
            _fields_ = [("type", ctypes.c_int), ("xkey", XKeyEvent), ("pad", ctypes.c_long * 24)]

        ev = XEvent()
        lib = self._lib
        lib.XPending.argtypes = [ctypes.c_void_p]
        lib.XPending.restype = ctypes.c_int
        lib.XNextEvent.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
        while not self._stop.is_set():
            if lib.XPending(self._dpy):
                lib.XNextEvent(self._dpy, ctypes.byref(ev))
                if ev.type == KeyPress and self._grabbed:
                    if ev.xkey.keycode == self._esc:
                        self.on_escape()
                    elif ev.xkey.keycode == self._f11:
                        self.on_f11()
            else:
                time.sleep(0.03)

    def stop(self) -> None:
        self._stop.set()
        self.grab(False)


def lock_alive() -> bool:
    if not os.path.exists(LOCK):
        return False
    try:
        pid = int(open(LOCK).read().strip() or "0")
        cmd = open(f"/proc/{pid}/cmdline", "rb").read().replace(b"\0", b" ").decode()
        return "window-sidepanel.py" in cmd
    except (OSError, ValueError):
        return False


def ensure_single() -> bool:
    os.makedirs(os.path.dirname(LOCK), exist_ok=True)
    if lock_alive():
        return False
    with open(LOCK, "w") as f:
        f.write(str(os.getpid()))
    return True


def gui() -> None:
    if not ensure_single():
        return

    import gi

    gi.require_version("Gtk", "3.0")
    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk, GLib, Gtk

    css = b"""
    window { background-color: #2b2b2b; }
    button {
      background-image: none;
      background-color: #2b2b2b;
      color: #e8e8e8;
      border: none;
      border-radius: 6px;
      padding: 4px 0;
      min-height: 36px;
      font-size: 14px;
    }
    button:hover { background-color: #3a3a3a; }
    label.hint { color: #888; font-size: 8px; }
    """
    provider = Gtk.CssProvider()
    provider.load_from_data(css)
    Gtk.StyleContext.add_provider_for_screen(
        Gdk.Screen.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )

    win = Gtk.Window(title=PANEL_TITLE)
    win.set_default_size(PANEL_W, 520)
    win.set_keep_above(True)
    win.set_decorated(False)
    win.set_resizable(False)
    win.set_skip_taskbar_hint(True)
    try:
        win.set_type_hint(Gdk.WindowTypeHint.UTILITY)
    except Exception:
        pass

    box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=1)
    box.set_margin_top(2)
    box.set_margin_bottom(2)
    box.set_margin_start(1)
    box.set_margin_end(1)
    win.add(box)

    tip = Gtk.Label(label="")
    tip.set_line_wrap(True)
    tip.set_max_width_chars(5)
    tip.get_style_context().add_class("hint")
    panel_xid: list[int] = [0]

    def flash(msg: str) -> None:
        tip.set_text(msg)
        GLib.timeout_add(2000, lambda: tip.set_text("") or False)

    def our_xid() -> str | None:
        if panel_xid[0]:
            return hex(panel_xid[0])
        gdk_win = win.get_window()
        if gdk_win is None:
            return None
        try:
            panel_xid[0] = int(gdk_win.get_xid())
        except Exception:
            return None
        return hex(panel_xid[0])

    missing_ticks = {"n": 0, "seen": False}

    def move_panel(px: int, py: int, ph: int) -> None:
        xid = our_xid()
        if xid:
            try:
                import ctypes
                import ctypes.util

                lib = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11"))
                lib.XOpenDisplay.restype = ctypes.c_void_p
                dpy = lib.XOpenDisplay(None)
                if dpy:
                    lib.XMoveResizeWindow(
                        dpy, ctypes.c_ulong(int(xid, 16)), px, py, PANEL_W, ph
                    )
                    lib.XFlush(dpy)
                    lib.XCloseDisplay(dpy)
                    return
            except Exception:
                pass
        win.move(px, py)
        win.resize(PANEL_W, ph)

    def place() -> None:
        hide_stock_toolbar()
        geo = emu_geom()
        # Emülatör yoksa şeridi gösterme (ekran kenarında asılı kalmasın)
        if not geo:
            missing_ticks["n"] += 1
            win.hide()
            win.set_keep_above(False)
            grabber.grab(False)
            # Bir kez görüldüyse kısa süre sonra çık; hiç yoksa ~60 sn bekle
            limit = 10 if missing_ticks["seen"] else 75
            if missing_ticks["n"] >= limit:
                win.destroy()
            return
        missing_ticks["n"] = 0
        missing_ticks["seen"] = True
        sw, sh = screen_size()
        x, y, w, h, _ = geo
        if is_fullscreen():
            px, py, ph = sw - PANEL_W, 0, min(560, sh)
        else:
            px = min(x + w, sw - PANEL_W)
            py = max(y, 0)
            ph = max(h, 400)
        win.show_all()
        move_panel(px, py, ph)
        win.set_keep_above(True)

    def apply_mode(mode: str) -> None:
        flash(set_mode(mode))
        GLib.timeout_add(200, place)
        grabber.grab(mode == "fullscreen" or is_fullscreen())

    def on_esc() -> None:
        GLib.idle_add(apply_mode, "window")

    def on_f11() -> None:
        def tog():
            apply_mode("window" if is_fullscreen() else "fullscreen")

        GLib.idle_add(tog)

    grabber = EscGrabber(on_esc, on_f11)
    threading.Thread(target=grabber.loop, daemon=True).start()
    grabber.grab(is_fullscreen())

    actions = [
        ("⏻", "Güç", lambda: (power(), flash("Güç"))),
        ("＋", "Ses +", lambda: (vol(1), flash("Ses+"))),
        ("－", "Ses −", lambda: (vol(-1), flash("Ses−"))),
        ("▣", "Ekran görüntüsü", lambda: flash(os.path.basename(screenshot()) or "SS hata")),
        ("⛶", "Tam ekran", lambda: apply_mode("fullscreen")),
        ("▭", "Tam pencere", lambda: apply_mode("maximize")),
        ("⤢", "Çık (Esc)", lambda: apply_mode("window")),
        ("✕", "Kapat", lambda: (close_emulator(), flash("Kapat"))),
    ]
    for glyph, tooltip, cb in actions:
        btn = Gtk.Button(label=glyph)
        btn.set_tooltip_text(tooltip)
        btn.connect("clicked", lambda _b, c=cb: c())
        box.pack_start(btn, False, False, 0)

    box.pack_end(tip, False, False, 2)

    def on_key(_w, event):
        if event.keyval == Gdk.KEY_Escape:
            apply_mode("window")
            return True
        if event.keyval == Gdk.KEY_F11:
            on_f11()
            return True
        return False

    win.connect("key-press-event", on_key)

    def tick():
        place()
        grabber.grab(is_fullscreen())
        return True

    def on_destroy(_w):
        grabber.stop()
        try:
            if os.path.exists(LOCK):
                os.remove(LOCK)
        except OSError:
            pass
        Gtk.main_quit()

    win.connect("destroy", on_destroy)
    # Emülatör yokken boş şerit gösterme
    if emu_geom():
        win.show_all()
        hide_stock_toolbar()
        place()
    else:
        win.hide()
    GLib.timeout_add(800, tick)
    Gtk.main()


def main() -> None:
    if len(sys.argv) > 1:
        arg = sys.argv[1].strip().lower()
        if arg in {"fullscreen", "maximize", "window"}:
            print(set_mode(arg))
            return
        if arg == "hide-stock":
            hide_stock_toolbar()
            return
    gui()


if __name__ == "__main__":
    main()
