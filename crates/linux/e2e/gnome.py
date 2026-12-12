import os
import pathlib
import subprocess
import sys
import threading
import time

import gi

from gi.repository import Gio, GLib

import harness

CI_FLAG = "--ci-runner"
SESSION_FLAG = "PITH_E2E_GNOME"
SHELL = "org.gnome.Shell"
EXTENSION = "org.pith.Shell"
EXTENSION_PATH = "/org/pith/Shell"
APP = "org.pith.Pith"
APP_PATH = "/org/pith/Pith"
REMOTE = "org.gnome.Mutter.RemoteDesktop"
REMOTE_PATH = "/org/gnome/Mutter/RemoteDesktop"
SCREENSHOT = "org.gnome.Shell.Screenshot"
SCREENSHOT_PATH = "/org/gnome/Shell/Screenshot"
KEY_TAB = 0xFF09
POLL_SECONDS = 0.1
WINDOW_SECONDS = 40.0
CALL_MS = 5000
APP_XML = f"""
<node><interface name="{APP}">
<method name="Press"><arg type="i" direction="in" name="id"/></method>
<method name="Open"/>
</interface></node>"""


def require_session():
    if (
        os.environ.get("CI") != "true"
        or os.environ.get(SESSION_FLAG) != "1"
        or CI_FLAG not in sys.argv
        or not os.environ.get("WAYLAND_DISPLAY")
    ):
        sys.exit(
            f"refusing to inject input: needs CI=true, {CI_FLAG} and the "
            f"session gnome.sh started ({SESSION_FLAG})"
        )


def wait_for(produce, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = produce()
        if value:
            return value
        time.sleep(POLL_SECONDS)
    return None


class Bus:
    def __init__(self):
        self.connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        self.presses = []

    def call(self, name, path, interface, method, parameters=None, reply=None):
        return self.connection.call_sync(
            name,
            path,
            interface,
            method,
            parameters,
            GLib.VariantType(reply) if reply else None,
            Gio.DBusCallFlags.NONE,
            CALL_MS,
            None,
        )

    def own_app(self):
        node = Gio.DBusNodeInfo.new_for_xml(APP_XML)

        def handle(_c, _s, _p, _i, method, parameters, invocation):
            if method == "Press":
                self.presses.append(parameters.unpack()[0])
            invocation.return_value(None)

        self.connection.register_object(
            APP_PATH, node.interfaces[0], handle, None, None
        )
        Gio.bus_own_name_on_connection(
            self.connection, APP, Gio.BusNameOwnerFlags.NONE, None, None
        )
        threading.Thread(target=GLib.MainLoop().run, daemon=True).start()

    def owned(self, name):
        reply = self.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "NameHasOwner",
            GLib.Variant("(s)", (name,)),
            "(b)",
        )
        return reply.unpack()[0]


class Input:
    def __init__(self, bus):
        self.bus = bus
        reply = bus.call(REMOTE, REMOTE_PATH, REMOTE, "CreateSession", None, "(o)")
        self.session = reply.unpack()[0]
        bus.call(REMOTE, self.session, f"{REMOTE}.Session", "Start")

    def key(self, keysym):
        require_session()
        for state in (True, False):
            self.bus.call(
                REMOTE,
                self.session,
                f"{REMOTE}.Session",
                "NotifyKeyboardKeysym",
                GLib.Variant("(ub)", (keysym, state)),
            )


class Extension:
    def __init__(self, bus):
        self.bus = bus

    def call(self, method, parameters=None, reply=None):
        return self.bus.call(
            EXTENSION, EXTENSION_PATH, EXTENSION, method, parameters, reply
        )

    def focused(self):
        x, y, width, height = self.call("Focused", None, "(iiii)").unpack()
        return {"x": x, "y": y, "width": width, "height": height}

    def grab(self, accelerator, ident):
        return self.call(
            "Grab", GLib.Variant("(si)", (accelerator, ident)), "(b)"
        ).unpack()[0]

    def show(self, x, y, width, height, pixels):
        self.call(
            "Show",
            GLib.Variant("(iiiiay)", (x, y, width, height, list(pixels))),
        )


def evaluate(bus, script):
    ok, value = bus.call(
        SHELL, "/org/gnome/Shell", SHELL, "Eval", GLib.Variant("(s)", (script,)), "(bs)"
    ).unpack()
    return value if ok else None


def leave_overview(bus):
    wait_for(lambda: evaluate(bus, "Main.layoutManager._startingUp") == "false", WINDOW_SECONDS)

    def left():
        if evaluate(bus, "Main.overview.visible") == "false":
            return True
        evaluate(bus, "Main.overview.hide()")
        return False

    return wait_for(left, WINDOW_SECONDS)


def describe(bus):
    script = (
        "JSON.stringify({overview: Main.overview.visible, mode: Main.actionMode, focus: global.display.focus_window && global.display.focus_window.title, "
        "windows: global.get_window_actors().map(a => [a.meta_window.title, a.meta_window.get_frame_rect().x, "
        "a.meta_window.get_frame_rect().y, a.meta_window.get_frame_rect().width])})"
    )
    reply = bus.call(SHELL, "/org/gnome/Shell", SHELL, "Eval", GLib.Variant("(s)", (script,)), "(bs)")
    return reply.unpack()


def screenshot(bus, area, path):
    x, y, width, height = area
    bus.call(
        SCREENSHOT,
        SCREENSHOT_PATH,
        SCREENSHOT,
        "ScreenshotArea",
        GLib.Variant("(iiiibs)", (x, y, width, height, False, str(path))),
        "(bs)",
    )
    from gi.repository import GdkPixbuf

    return GdkPixbuf.Pixbuf.new_from_file(str(path))


def pixel(pixbuf, x, y):
    data = pixbuf.get_pixels()
    offset = y * pixbuf.get_rowstride() + x * pixbuf.get_n_channels()
    return tuple(data[offset : offset + 3])


def rows(scratch):
    bus = Bus()
    bus.own_app()
    out = []
    ready = wait_for(lambda: bus.owned(EXTENSION), WINDOW_SECONDS)
    out.append(("Extension", "the extension owns org.pith.Shell", bool(ready), ""))
    if not ready:
        return out
    shell = Extension(bus)
    out.append(("Extension", "no window, no rect", shell.focused()["width"] == 0, ""))
    keyboard = Input(bus)
    leave_overview(bus)
    fixture = subprocess.Popen([sys.executable, harness.GTK_FIXTURE, "3.0", "textview"])
    try:
        window = wait_for(lambda: shell.focused() if shell.focused()["width"] else None, WINDOW_SECONDS)
        out.append(("Extension", "the focused window has a rect", window is not None, f"{window} {describe(bus)} exit={fixture.poll()}"))
        out.append(("Extension", "Tab is grabbed", shell.grab("Tab", 7), ""))
        keyboard.key(KEY_TAB)
        reached = wait_for(lambda: bus.presses, 5.0)
        out.append(("Extension", "a grabbed Tab reaches Pith", reached == [7], f"{bus.presses}"))
        red = bytes([0, 0, 255, 255]) * (120 * 24)
        shell.show(300, 300, 120, 24, red)
        time.sleep(1.0)
        shot = screenshot(bus, (0, 0, 1280, 800), scratch / "shown.png")
        colour = pixel(shot, 330, 310)
        out.append(("Extension", "the overlay shows its pixels", colour == (255, 0, 0), f"{colour}"))
        shell.call("Hide")
        time.sleep(0.5)
        shot = screenshot(bus, (0, 0, 1280, 800), scratch / "hidden.png")
        colour = pixel(shot, 330, 310)
        out.append(("Extension", "hide removes them", colour != (255, 0, 0), f"{colour}"))
    finally:
        fixture.kill()
        fixture.wait()
    return out


def main():
    require_session()
    scratch = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
    result = rows(scratch)
    harness.report(result)
    sys.exit(0 if all(ok is not False for _, _, ok, _ in result) else 1)


if __name__ == "__main__":
    main()
