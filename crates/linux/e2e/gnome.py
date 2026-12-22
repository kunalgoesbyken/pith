import argparse
import json
import os
import pathlib
import subprocess
import sys
import threading
import time

from gi.repository import Gio, GLib, GdkPixbuf

import harness

CI_FLAG = "--ci-runner"
SESSION_FLAG = "PITH_E2E_GNOME"
SHELL = "org.gnome.Shell"
SHELL_PATH = "/org/gnome/Shell"
EXTENSION = "org.pith.Shell"
EXTENSION_PATH = "/org/pith/Shell"
APP = "org.pith.Pith"
APP_PATH = "/org/pith/Pith"
REMOTE = "org.gnome.Mutter.RemoteDesktop"
REMOTE_PATH = "/org/gnome/Mutter/RemoteDesktop"
SCREENSHOT = "org.gnome.Shell.Screenshot"
SCREENSHOT_PATH = "/org/gnome/Shell/Screenshot"
FIXTURE_TITLE = "pith-gtk3-textview"
KEY_TAB = 0xFF09
GHOST_TEXT = " ghost words after the caret"
POLL_SECONDS = 0.1
WINDOW_SECONDS = 40.0
KEYS_SECONDS = 15.0
SETTLE_SECONDS = 1.0
CALL_MS = 5000
SCREEN = (0, 0, 1280, 800)
CARET_OFFSET = 20
CARET_TOP = 60
CARET_HEIGHT = 20
GHOST_WIDTH = 360
MAX_GRABS = 16
OVERLAY_COLOUR = (255, 0, 0)
APP_XML = f"""
<node><interface name="{APP}">
<method name="Press"><arg type="i" direction="in" name="id"/></method>
<method name="Open"/>
<method name="Activate"><arg type="i" direction="in" name="index"/></method>
</interface></node>"""
PHASES = ("install", "run")
EXTENSION_SOURCE = pathlib.Path(harness.__file__).resolve().parents[1] / "src/wayland/compositor/gnome"
MENU = [
    ("Pith is ready", 1, False, False),
    ("", 2, False, False),
    ("Pause", 0, True, False),
    ("Start at login", 3, True, True),
]
MAX_MENU = 32
PANEL_ITEMS = (
    "(() => { const button = Main.panel.statusArea.pith; "
    "return JSON.stringify(button ? button.menu._getMenuItems()"
    ".map(item => item.label ? item.label.text : '') : null); })()"
)
STALE_STUB = str(pathlib.Path(harness.__file__).resolve().parent / "extension-stub.py")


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
        self.activations = []
        self.changes = []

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
            if method == "Activate":
                self.activations.append(parameters.unpack()[0])
            invocation.return_value(None)

        self.connection.register_object(APP_PATH, node.interfaces[0], handle, None, None)
        self.registration = Gio.bus_own_name_on_connection(
            self.connection, APP, Gio.BusNameOwnerFlags.NONE, None, None
        )
        threading.Thread(target=GLib.MainLoop().run, daemon=True).start()

    def watch_focus(self):
        self.connection.signal_subscribe(
            EXTENSION,
            EXTENSION,
            "FocusedChanged",
            EXTENSION_PATH,
            None,
            Gio.DBusSignalFlags.NONE,
            lambda *_: self.changes.append(time.monotonic()),
        )

    def stranger(self):
        address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION, None)
        return Gio.DBusConnection.new_for_address_sync(
            address,
            Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION,
            None,
            None,
        )

    def disown_app(self):
        Gio.bus_unown_name(self.registration)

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

    def evaluate(self, script):
        ok, value = self.call(
            SHELL, SHELL_PATH, SHELL, "Eval", GLib.Variant("(s)", (script,)), "(bs)"
        ).unpack()
        return value if ok else None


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
        return self.bus.call(EXTENSION, EXTENSION_PATH, EXTENSION, method, parameters, reply)

    def focused(self):
        x, y, width, height = self.call("Focused", None, "(iiii)").unpack()
        return {"x": x, "y": y, "width": width, "height": height}

    def grab(self, accelerator, ident):
        return self.call("Grab", GLib.Variant("(si)", (accelerator, ident)), "(b)").unpack()[0]

    def ungrab(self, ident):
        self.call("Ungrab", GLib.Variant("(i)", (ident,)))

    def version(self):
        return self.call("Version", None, "(u)").unpack()[0]

    def menu(self, items):
        self.call("SetMenu", GLib.Variant("(a(subb))", (items,)))

    def show(self, x, y, width, height, pixels):
        self.call("Show", GLib.Variant("(iiiiay)", (x, y, width, height, list(pixels))))

    def answers(self):
        try:
            self.focused()
            return True
        except GLib.Error:
            return False

    def accepts(self, method, parameters):
        try:
            reply = self.call(method, parameters)
        except GLib.Error:
            return False
        values = reply.unpack() if reply is not None else ()
        return values != (False,)

    def refuses(self, *shape):
        try:
            self.show(*shape)
        except GLib.Error:
            return True
        return False


def shipped(name):
    return (EXTENSION_SOURCE / name).read_text()


def shipped_version():
    return json.loads(shipped("metadata.json"))["version"]


def panel_labels(bus):
    found = bus.evaluate(PANEL_ITEMS)
    return json.loads(json.loads(found)) if found else None


def choose(bus, index):
    bus.evaluate(
        f"Main.panel.statusArea.pith.menu._getMenuItems()[{index}].emit('activate', null); 1"
    )


def menu_refused(shell, items):
    try:
        shell.menu(items)
    except GLib.Error:
        return True
    return False


def stranger_denied(bus):
    other = bus.stranger()
    try:
        other.call_sync(
            EXTENSION,
            EXTENSION_PATH,
            EXTENSION,
            "SetMenu",
            GLib.Variant("(a(subb))", (MENU,)),
            None,
            Gio.DBusCallFlags.NONE,
            CALL_MS,
            None,
        )
    except GLib.Error as error:
        return "AccessDenied" in str(error)
    finally:
        other.close_sync(None)
    return False


def move_fixture(bus, script):
    bus.evaluate(
        "global.get_window_actors().map(a => a.meta_window)"
        f".filter(w => w.title === '{FIXTURE_TITLE}').forEach(w => {{ const r = w.get_frame_rect(); {script} }}); 1"
    )


def panel_rows(bus, shell):
    rows = []
    rows.append(("Panel", "the extension reports the version in its metadata", shell.version() == shipped_version(), f"{shell.version()}"))
    rows.append(("Panel", "a second connection may not set the menu", stranger_denied(bus), ""))
    shell.menu(MENU)
    labels = wait_for(lambda: panel_labels(bus), 5.0)
    rows.append(("Panel", "SetMenu puts a Pith menu in the top bar", labels is not None and len(labels) == len(MENU) and labels[0] == "Pith is ready" and labels[2] == "Pause", f"{labels}"))
    choose(bus, 2)
    choose(bus, 3)
    picked = wait_for(lambda: len(bus.activations) == 2 and bus.activations, 5.0)
    rows.append(("Panel", "choosing an item tells Pith its position", picked == [2, 3], f"{bus.activations}"))
    choose(bus, 0)
    time.sleep(SETTLE_SECONDS / 2)
    rows.append(("Panel", "a status line is not a choice", bus.activations == [2, 3], f"{bus.activations}"))
    hostile = [[("x", 0, True, False)] * (MAX_MENU + 1), [("x", 9, True, False)]]
    rows.append(("Panel", "a menu that is too long or has an unknown kind is refused", all(menu_refused(shell, items) for items in hostile), ""))
    rows.append(("Panel", "a refused menu leaves the last one", panel_labels(bus) is not None and len(panel_labels(bus)) == len(MENU), f"{panel_labels(bus)}"))
    shell.menu([("y" * 500, 0, True, False)])
    cut = wait_for(lambda: panel_labels(bus), 5.0)
    rows.append(("Panel", "a long label is cut", cut is not None and 0 < len(cut[0]) <= 120, f"{[len(label) for label in cut or []]}"))
    shell.menu([])
    rows.append(("Panel", "an empty menu takes the button away", wait_for(lambda: panel_labels(bus) is None, 5.0) is True, f"{panel_labels(bus)}"))
    shell.menu(MENU)
    rows.append(("Panel", "the menu can be shown again", wait_for(lambda: panel_labels(bus), 5.0) is not None, ""))
    return rows


def moved_rows(bus, shell):
    rows = []
    bus.watch_focus()
    before = shell.focused()
    seen = len(bus.changes)
    move_fixture(bus, "w.move_frame(true, r.x + 40, r.y + 30);")
    shifted = wait_for(lambda: shell.focused()["x"] != before["x"], 5.0)
    rows.append(("Extension", "FocusedChanged follows a move", wait_for(lambda: len(bus.changes) > seen, 5.0) is True, f"{len(bus.changes) - seen} signals"))
    rows.append(("Extension", "Focused reports the moved window", bool(shifted), f"{before} then {shell.focused()}"))
    seen = len(bus.changes)
    moved = shell.focused()
    move_fixture(bus, "w.move_resize_frame(true, r.x, r.y, r.width + 60, r.height + 30);")
    grown = wait_for(lambda: shell.focused()["width"] != moved["width"], 5.0)
    rows.append(("Extension", "FocusedChanged follows a resize", wait_for(lambda: len(bus.changes) > seen, 5.0) is True, f"{len(bus.changes) - seen} signals"))
    rows.append(("Extension", "Focused reports the resized window", bool(grown), f"{moved} then {shell.focused()}"))
    return rows


def leave_overview(bus):

    wait_for(lambda: bus.evaluate("Main.layoutManager._startingUp") == "false", WINDOW_SECONDS)

    def left():
        if bus.evaluate("Main.overview.visible") == "false":
            return True
        bus.evaluate("Main.overview.hide()")
        return False

    wait_for(left, WINDOW_SECONDS)
    bus.evaluate(
        "if (Main.actionMode === 0) { const grab = Main.pushModal(Main.layoutManager.uiGroup); Main.popModal(grab); } 1"
    )
    return bus.evaluate("Main.actionMode") == "1"


def window_frame(bus):
    script = (
        "JSON.stringify(global.get_window_actors().map(a => a.meta_window)"
        f".filter(w => w.title === '{FIXTURE_TITLE}')"
        ".map(w => w.get_frame_rect()).map(r => ({x: r.x, y: r.y, width: r.width, height: r.height}))[0] || null)"
    )
    found = bus.evaluate(script)
    frame = json.loads(json.loads(found)) if found else None
    return None if frame is None else {key: frame[key] for key in ("x", "y", "width", "height")}


def screenshot(bus, area, path):
    x, y, width, height = area
    pathlib.Path(path).parent.mkdir(parents=True, exist_ok=True)
    bus.call(
        SCREENSHOT,
        SCREENSHOT_PATH,
        SCREENSHOT,
        "ScreenshotArea",
        GLib.Variant("(iiiibs)", (x, y, width, height, False, str(path))),
        "(bs)",
    )
    return GdkPixbuf.Pixbuf.new_from_file(str(path))


def pixel(pixbuf, x, y):
    data = pixbuf.get_pixels()
    offset = y * pixbuf.get_rowstride() + x * pixbuf.get_n_channels()
    return tuple(data[offset : offset + 3])


def differs(before, after):
    return before.get_pixels() != after.get_pixels()


def region_of(window):
    return {
        "x": window["x"] + CARET_OFFSET,
        "y": window["y"] + CARET_TOP,
        "width": GHOST_WIDTH,
        "height": CARET_HEIGHT,
    }


def focus(bus):
    bus.evaluate(
        "global.get_window_actors().map(a => a.meta_window)"
        f".filter(w => w.title === '{FIXTURE_TITLE}').forEach(w => w.activate(global.get_current_time()))"
    )
    return bus.evaluate("global.display.focus_window !== null") == "true"


def diagnose(bus):
    return bus.evaluate(
        "JSON.stringify({mode: Main.actionMode, overview: Main.overview.visible, "
        "focus: global.display.focus_window ? global.display.focus_window.title : null, "
        "seen: globalThis.pithSeen || null})"
    )


class Fixture:
    def __init__(self, bus):
        self.process = subprocess.Popen(
            [sys.executable, harness.GTK_FIXTURE, "3.0", "textview"]
        )
        self.window = wait_for(lambda: window_frame(bus), WINDOW_SECONDS)
        wait_for(lambda: focus(bus), WINDOW_SECONDS)

    def stop(self):
        self.process.kill()
        self.process.wait()


def from_a_stranger(method, *arguments):
    done = subprocess.run(
        [
            "dbus-send",
            "--session",
            "--print-reply",
            f"--dest={EXTENSION}",
            EXTENSION_PATH,
            f"{EXTENSION}.{method}",
            *arguments,
        ],
        capture_output=True,
        text=True,
    )
    return done.returncode != 0 and "AccessDenied" in done.stderr


def who_owns(bus, name):
    try:
        owner = bus.call(
            "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
            "GetNameOwner", GLib.Variant("(s)", (name,)), "(s)",
        ).unpack()[0]
        pid = bus.call(
            "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
            "GetConnectionUnixProcessID", GLib.Variant("(s)", (owner,)), "(u)",
        ).unpack()[0]
        return f"{name} owned by {owner} pid {pid} {pathlib.Path(f'/proc/{pid}/cmdline').read_text().replace(chr(0), ' ')}"
    except (GLib.Error, OSError):
        return f"{name} has no owner"


def run_support(binary, *arguments, **environment):
    done = subprocess.run(
        [binary, *arguments], capture_output=True, text=True, env=dict(os.environ, **environment)
    )
    return done.stdout.strip()


def gsettings(*args):
    return subprocess.run(
        ["gsettings", *args], capture_output=True, text=True, check=True
    ).stdout.strip()


def install_rows(support):
    uuid = json.loads(
        (pathlib.Path(harness.__file__).resolve().parents[1] / "src/wayland/compositor/gnome/metadata.json").read_text()
    )["uuid"]
    target = pathlib.Path(os.environ["XDG_DATA_HOME"]) / "gnome-shell/extensions" / uuid
    schema = "org.gnome.shell"
    rows = []
    asked = run_support(support)
    rows.append(("Install", "a plain start names the install flag", "pith --install-gnome-extension" in asked and "issues/133" in asked, asked))
    rows.append(("Install", "a plain start installs nothing", not target.exists() and gsettings("get", schema, "enabled-extensions") == "['other@example.com']", f"{target.exists()} {gsettings('get', schema, 'enabled-extensions')}"))
    gsettings("set", schema, "disable-user-extensions", "true")
    off = run_support(support, "install")
    rows.append(("Install", "extensions switched off are named and nothing is written", "switched off" in off and not target.exists(), off))
    gsettings("set", schema, "disable-user-extensions", "false")
    first = run_support(support, "install")
    rows.append(("Install", "the flag says to log out and in", "Log out and back in" in first and str(target) in first, first))
    rows.append(("Install", "both files are placed", all((target / name).is_file() for name in ("metadata.json", "extension.js")), str(target)))
    enabled = gsettings("get", schema, "enabled-extensions")
    disabled = gsettings("get", schema, "disabled-extensions")
    rows.append(("Install", "other extensions are kept and ours is added", enabled == f"['other@example.com', '{uuid}']", enabled))
    rows.append(("Install", "ours leaves the disabled list", uuid not in disabled, disabled))
    again = run_support(support, "install")
    rows.append(("Install", "installing twice changes nothing", "already installed and switched on" in again and gsettings("get", schema, "enabled-extensions") == enabled, again))
    waiting = run_support(support)
    rows.append(("Install", "a start before the relogin explains itself", "not running it" in waiting and "gnome-extensions info" in waiting, waiting))
    return rows


WATCH_GRABS = (
    "globalThis.pithSeen = globalThis.pithSeen || []; globalThis.pithSeen.length = 0; "
    "if (!globalThis.pithWatching) { globalThis.pithWatching = true; "
    "global.display.connect('accelerator-activated', (display, action) => globalThis.pithSeen.push(action)); } 1"
)
RESET_GRABS = "globalThis.pithSeen.length = 0; 1"


def grabs_fired(bus):
    return len(json.loads(json.loads(bus.evaluate("JSON.stringify(globalThis.pithSeen)"))))


def start_keys(binary, mode, bus):
    keys = subprocess.Popen([binary, mode], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    noise = []
    line = keys.stderr.readline().strip()
    while line and line != "ready" and line[0].isdigit():
        noise.append(line)
        line = keys.stderr.readline().strip()
    if line != "ready":
        keys.kill()
        line = " | ".join([*noise, line, keys.stderr.read().strip(), who_owns(bus, APP)])
    return keys, line


def keys_rows(binary, bus, keyboard):
    rows = []
    bus.evaluate(WATCH_GRABS)
    for mode in ("consume", "replay"):
        keys, line = start_keys(binary, mode, bus)
        try:
            rows.append(("Keys", f"{mode}: tab is grabbed", line == "ready", line))
            if line != "ready":
                continue
            bus.evaluate(RESET_GRABS)
            keyboard.key(KEY_TAB)
            seen = wait_for(lambda: keys.stdout.readline().strip(), KEYS_SECONDS)
            released = wait_for(lambda: keys.stdout.readline().strip(), KEYS_SECONDS)
            time.sleep(SETTLE_SECONDS)
            rows.append(("Keys", f"{mode}: the press reaches pith", bool(seen) and seen.startswith("key Some"), f"{seen!r} then {released!r}"))
            fired = grabs_fired(bus)
            rows.append(("Keys", f"{mode}: the shell took the tab once", fired == 1, f"{fired} activations"))
            if mode == "replay":
                keyboard.key(KEY_TAB)
                again = wait_for(lambda: keys.stdout.readline().strip(), KEYS_SECONDS)
                rows.append(("Keys", "replay: tab is grabbed again after the hand-back", bool(again) and again.startswith("key Some"), f"{again!r}"))
        finally:
            keys.kill()
            keys.wait()
    keys, line = start_keys(binary, "consume", bus)
    keys.kill()
    keys.wait()
    time.sleep(SETTLE_SECONDS)
    bus.evaluate(RESET_GRABS)
    keyboard.key(KEY_TAB)
    time.sleep(SETTLE_SECONDS)
    fired = grabs_fired(bus)
    rows.append(("Keys", "a killed pith gives tab back", line == "ready" and fired == 0, f"{fired} activations after the kill; {line}"))
    return rows


def ghost_rows(binary, bus, scratch):
    fixture = Fixture(bus)
    if fixture.window is None:
        return [("Overlay", "fixture window", False, "no window in the shell")]
    try:
        window = fixture.window
        region = region_of(window)
        caret = f"{region['x']},{region['y']},1,{CARET_HEIGHT}"
        area = (region["x"], region["y"], region["width"], region["height"])
        bare = screenshot(bus, area, scratch / "bare.png")
        process = subprocess.Popen([binary, "inline", caret, GHOST_TEXT], stderr=subprocess.PIPE, text=True)
        try:
            ready = process.stderr.readline().strip() == "shown"
            time.sleep(SETTLE_SECONDS)
            shown = screenshot(bus, area, scratch / "shown.png")
            screenshot(bus, SCREEN, pathlib.Path(os.environ.get("PITH_E2E_SHOTS", scratch)) / "ghost.png")
            return [("Overlay", "ghost draws over a window", ready and differs(bare, shown), f"ready={ready} region={region}")]
        finally:
            process.kill()
            process.wait()
    finally:
        fixture.stop()


def extension_rows(bus, keyboard, scratch):
    shell = Extension(bus)
    rows = []
    rows.append(("Extension", "no window, no rect", shell.focused()["width"] == 0, ""))
    fixture = Fixture(bus)
    try:
        frame = window_frame(bus)
        rect = shell.focused()
        rows.append(("Extension", "the focused rect is the window's client area", frame is not None and rect["width"] > 0 and rect["x"] >= frame["x"] and rect["y"] >= frame["y"], f"{rect} in {frame}"))
        for method, arguments in (
            ("Focused", []),
            ("Grab", ["string:Tab", "int32:5"]),
            ("Ungrab", ["int32:5"]),
            ("Press", ["string:Tab", "array:string:Control_L"]),
            ("Hide", []),
            ("Show", ["int32:0", "int32:0", "int32:1", "int32:1", "array:byte:0,0,0,255"]),
        ):
            rows.append(("Access", f"{method} from another connection is denied", from_a_stranger(method, *arguments), ""))
        rows.append(("Access", "the owner of org.pith.Pith is served", shell.focused()["width"] > 0, ""))
        rows += moved_rows(bus, shell)
        rows += panel_rows(bus, shell)
        unsafe = ["a", "space", "<Control><Alt>x", "<Control>Delete", "Tab<Control>", "<Control><Control>Tab", "<Hyper>Tab", "", "F25", "F0", "<Shift>a", "Fx", "<Control><Alt>F2", "<Alt>F4", "<Alt>Tab", "<Shift><Alt>Tab", "<Alt>Escape", "<Super>Escape", "<Control><Alt>Tab"]
        rows.append(("Access", "keys that type text or are not Pith's are not grabbed", not any(shell.accepts("Grab", GLib.Variant("(si)", (key, 40))) for key in unsafe), f"{unsafe}"))
        safe = ["Tab", "<Shift>Tab", "<Control>Right", "Escape", "F1", "F12", "<Control><Shift>space", "<Alt>j"]
        granted = [shell.accepts("Grab", GLib.Variant("(si)", (key, 50 + number))) for number, key in enumerate(safe)]
        rows.append(("Access", "Pith's own chords are grabbed", all(granted), f"{granted}"))
        for number in range(len(safe)):
            shell.ungrab(50 + number)
        press = lambda key, modifiers: shell.accepts("Press", GLib.Variant("(sas)", (key, modifiers)))
        outcomes = [press("Escape", []), press("Right", ["Control_L"]), press("Escape", []), press("a", []), press("Delete", []), press("Return", []), press("Right", ["Alt_L"]), press("Tab", ["Meta_L"]), press("F4", ["Alt_L"])]
        rows.append(("Access", "Press types a released chord once and nothing else", outcomes == [True, True, False, False, False, False, False, False, False], f"{outcomes}"))
        shell.grab("F1", 90)
        held = press("F1", [])
        shell.ungrab(90)
        rows.append(("Access", "Press refuses a chord that is still grabbed", not held and press("F1", []), f"{held}"))
        rows.append(("Access", "plain Tab can always be typed back", press("Tab", []) and press("Tab", []), ""))
        bus.evaluate(WATCH_GRABS)
        rows.append(("Extension", "Tab is grabbed", shell.grab("Tab", 7), ""))
        keyboard.key(KEY_TAB)
        reached = wait_for(lambda: bus.presses, 5.0)
        rows.append(("Extension", "a grabbed Tab reaches Pith", reached == [7], f"{bus.presses} {diagnose(bus)}"))
        shell.ungrab(7)
        red = bytes([0, 0, 255, 255]) * (120 * 24)
        shell.show(300, 300, 120, 24, red)
        time.sleep(SETTLE_SECONDS)
        colour = pixel(screenshot(bus, SCREEN, scratch / "shown.png"), 330, 310)
        rows.append(("Extension", "the overlay shows its pixels", colour == OVERLAY_COLOUR, f"{colour}"))
        shell.call("Hide")
        time.sleep(SETTLE_SECONDS / 2)
        colour = pixel(screenshot(bus, SCREEN, scratch / "hidden.png"), 330, 310)
        rows.append(("Extension", "hide removes them", colour != OVERLAY_COLOUR, f"{colour}"))
        hostile = [(0, 0, 0, 0, b""), (0, 0, 5000, 10, b"\0" * 5000 * 10 * 4), (0, 0, 10, 10, b"\0" * 5), (0, 0, -3, 4, b"")]
        rows.append(("Extension", "bad overlay sizes are refused", all(shell.refuses(*shape) for shape in hostile), f"{len(hostile)} shapes"))
        rows.append(("Extension", "the shell still answers", shell.answers(), ""))
        held = [shell.accepts("Grab", GLib.Variant("(si)", (key, 100 + number))) for number, key in enumerate(f"<Control>{letter}" for letter in "abcdefghijklmnopq")]
        rows.append(("Extension", f"at most {MAX_GRABS} grabs", held.count(True) == MAX_GRABS and held[-1] is False, f"{held.count(True)} accepted"))
        for number in range(MAX_GRABS + 1):
            shell.ungrab(100 + number)
    finally:
        fixture.stop()
    return rows


def stale_rows(support):
    target = pathlib.Path(os.environ["XDG_DATA_HOME"]) / "gnome-shell/extensions" / json.loads(shipped("metadata.json"))["uuid"]
    current = shipped_version()
    rows = []

    def asked(version):
        done = subprocess.run(
            ["dbus-run-session", "--", sys.executable, STALE_STUB, str(version), support],
            capture_output=True,
            text=True,
        )
        return done.stdout.strip()

    for label, version in (("has no Version method", "none"), ("is older", current - 1), ("is newer", current + 1)):
        text = asked(version)
        rows.append(("Stale", f"an extension that {label} is refused", "different copy" in text and "Log out and back in" in text, text))
    (target / "extension.js").write_text("// old\n")
    text = asked(current)
    rows.append(("Stale", "an extension at this version is accepted", text == "supported", text))
    rows.append(("Stale", "an old placed copy is refreshed without the log out", (target / "extension.js").read_text() == shipped("extension.js"), str(target)))
    return rows


def run_rows(options, scratch):

    bus = Bus()
    bus.own_app()
    ready = wait_for(lambda: bus.owned(EXTENSION), WINDOW_SECONDS)
    rows = [("Extension", "the extension owns org.pith.Shell", bool(ready), "")]
    if not ready:
        return rows
    rows.append(("Extension", "the shell is in normal mode", leave_overview(bus), diagnose(bus)))
    keyboard = Input(bus)
    supported = run_support(options.support)
    rows.append(("Pith", "a GNOME session with the extension is supported", supported == "supported", supported))
    rows += extension_rows(bus, keyboard, scratch)
    bus.disown_app()
    rows.append(("Access", "the stub gave org.pith.Pith back", wait_for(lambda: not bus.owned(APP), WINDOW_SECONDS), ""))
    rows.append(("Panel", "the button goes when Pith does", wait_for(lambda: panel_labels(bus) is None, WINDOW_SECONDS) is True, f"{panel_labels(bus)}"))
    rows += stale_rows(options.support)
    rows += ghost_rows(options.ghost, bus, scratch)
    rows += keys_rows(options.keys, bus, keyboard)
    return rows


def main():
    require_session()
    parser = argparse.ArgumentParser()
    parser.add_argument(CI_FLAG, action="store_true", required=True)
    parser.add_argument("--phase", choices=PHASES, required=True)
    parser.add_argument("--ghost", required=True)
    parser.add_argument("--keys", required=True)
    parser.add_argument("--support", required=True)
    options = parser.parse_args()
    scratch = pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
    if options.phase == "install":
        rows = install_rows(options.support)
    else:
        rows = run_rows(options, scratch)
    harness.report(rows)
    sys.exit(0 if all(ok is not False for _, _, ok, _ in rows) else 1)


if __name__ == "__main__":
    main()
