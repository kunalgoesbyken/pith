import argparse
import json
import os
import pathlib
import subprocess
import sys
import tempfile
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
TAB = "\t"
TYPED = "The quick brown fox jumps over the lazy dog"
PRIMER = " "
GHOST_TEXT = " ghost words after the caret"
POLL_SECONDS = 0.1
WINDOW_SECONDS = 40.0
KEYS_SECONDS = 15.0
SETTLE_SECONDS = 1.0
CALL_MS = 5000
KEY_DELAY_SECONDS = 0.03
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
</interface></node>"""
PHASES = ("install", "run")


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

        self.connection.register_object(APP_PATH, node.interfaces[0], handle, None, None)
        self.registration = Gio.bus_own_name_on_connection(
            self.connection, APP, Gio.BusNameOwnerFlags.NONE, None, None
        )
        threading.Thread(target=GLib.MainLoop().run, daemon=True).start()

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

    def type_text(self, text):
        for character in text:
            self.key(ord(character))
            time.sleep(KEY_DELAY_SECONDS)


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


ATSPI_DUMP = """
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi
out = []


def walk(node, depth):
    if depth > 8:
        return
    states = node.get_state_set()
    marks = "".join(
        mark
        for mark, state in (("A", Atspi.StateType.ACTIVE), ("F", Atspi.StateType.FOCUSED), ("f", Atspi.StateType.FOCUSABLE))
        if states.contains(state)
    )
    text = ""
    try:
        text = Atspi.Text.get_text(node, 0, 40)
    except Exception:
        pass
    out.append("  " * depth + f"{node.get_role_name()}:{node.get_name()!r}:{marks}:{text!r}")
    for index in range(node.get_child_count()):
        walk(node.get_child_at_index(index), depth + 1)


desktop = Atspi.get_desktop(0)
for index in range(desktop.get_child_count()):
    app = desktop.get_child_at_index(index)
    if app.get_name() != "gnome-shell":
        walk(app, 0)
print(" | ".join(line.strip() for line in out))
"""


def atspi_dump():
    done = subprocess.run([sys.executable, "-c", ATSPI_DUMP], capture_output=True, text=True, timeout=30)
    return (done.stdout + done.stderr).strip()[:1800]


def diagnose(bus):
    return bus.evaluate(
        "JSON.stringify({mode: Main.actionMode, overview: Main.overview.visible, "
        "focus: global.display.focus_window ? global.display.focus_window.title : null, "
        "seen: globalThis.pithSeen || null})"
    )


class Fixture:
    def __init__(self, bus):
        self.trace = tempfile.NamedTemporaryFile("w+", suffix=".wayland")
        self.process = subprocess.Popen(
            [sys.executable, harness.GTK_FIXTURE, "3.0", "textview"],
            stderr=self.trace,
            env=dict(os.environ, WAYLAND_DEBUG="1"),
        )
        self.window = wait_for(lambda: window_frame(bus), WINDOW_SECONDS)
        wait_for(lambda: focus(bus), WINDOW_SECONDS)

    def stop(self):
        self.process.kill()
        self.process.wait()

    def input_events(self):
        self.trace.seek(0)
        wanted = ("capabilities", "wl_keyboard", ".enter(", ".leave(", "xdg_toplevel@", "wl_pointer")
        lines = [line.strip()[:110] for line in self.trace if any(word in line for word in wanted) and "-> " not in line]
        return f"{len(lines)} lines: " + " | ".join(lines[:14])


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


def keys_rows(binary, probe_binary, bus, keyboard):
    rows = []
    for mode in ("consume", "replay"):
        fixture = Fixture(bus)
        probe = harness.Probe(probe_binary, "--allow-accessibility")
        keys = subprocess.Popen(
            [binary, mode], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True
        )
        try:
            line = keys.stderr.readline().strip()
            noise = []
            while line and line != "ready" and line[0].isdigit():
                noise.append(line)
                line = keys.stderr.readline().strip()
            ready = line == "ready"
            if not ready:
                keys.kill()
                line = " | ".join([*noise, line, keys.stderr.read().strip(), who_owns(bus, APP)])
            rows.append(("Keys", f"{mode}: tab is grabbed", ready, line))
            if not ready:
                continue
            probe.wait(lambda snapshot: snapshot["before"] == "")
            keyboard.key(KEY_TAB)
            seen = wait_for(lambda: keys.stdout.readline().strip(), KEYS_SECONDS)
            released = wait_for(lambda: keys.stdout.readline().strip(), KEYS_SECONDS)
            keyboard.type_text("x")
            after = probe.wait(lambda snapshot: snapshot["before"].endswith("x"))
            text = after["before"] if after else None
            got_tab = text is not None and TAB in text
            rows.append(("Keys", f"{mode}: the press reaches pith", bool(seen) and seen.startswith("key Some"), f"{seen!r} then {released!r}"))
            rows.append(("Keys", f"{mode}: the app {'gets' if mode == 'replay' else 'does not get'} the tab", got_tab == (mode == "replay"), f"field text {text!r}"))
        finally:
            keys.kill()
            keys.wait()
            probe.stop()
            fixture.stop()
    fixture = Fixture(bus)
    probe = harness.Probe(probe_binary, "--allow-accessibility")
    keys = subprocess.Popen([binary, "consume"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        keys.stderr.readline()
        keys.kill()
        keys.wait()
        time.sleep(SETTLE_SECONDS)
        probe.wait(lambda snapshot: snapshot["before"] == "")
        keyboard.key(KEY_TAB)
        after = probe.wait(lambda snapshot: TAB in snapshot["before"])
        rows.append(("Keys", "a killed pith gives tab back to the app", after is not None, harness.short(probe.latest())))
    finally:
        probe.stop()
        fixture.stop()
    return rows


def probe_rows(binary, bus, keyboard):
    fixture = Fixture(bus)
    rows = []
    if fixture.window is None:
        return [("GTK 3", "fixture window", False, "no window in the shell")]
    probe = harness.Probe(binary, "--allow-accessibility", "--claim")
    try:
        table = harness.Table("GTK 3 on GNOME", probe)
        seen = probe.wait(lambda snapshot: snapshot["app"] == harness.HOSTED_APP)
        rows.append(("GTK 3 on GNOME", "atspi lists the fixture", seen is not None, atspi_dump()))
        table.step("field is read", lambda: keyboard.type_text(PRIMER + TYPED), lambda snapshot: snapshot["before"].endswith(TYPED))
        window = fixture.window

        def inside(snapshot):
            rect = harness.caret(snapshot)
            return (
                rect is not None
                and rect["height"] > 0
                and window["x"] <= rect["x"] <= window["x"] + window["width"]
                and window["y"] <= rect["y"] <= window["y"] + window["height"]
            )

        table.step(f"caret is inside the window at {window['x']},{window['y']}", lambda: None, inside)
        rows.extend(table.rows)
        rows.append(("GTK 3 on GNOME", "atspi after typing", True, atspi_dump()))
        rows.append(("GTK 3 on GNOME", "wayland input seen by the app", True, fixture.input_events()))
    finally:
        probe.stop()
        fixture.stop()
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
        unsafe = ["a", "space", "<Control><Alt>x", "<Control>Delete", "Tab<Control>", "<Control><Control>Tab", "<Hyper>Tab", "", "F25", "F0", "<Shift>a", "Fx"]
        rows.append(("Access", "keys that type text or are not Pith's are not grabbed", not any(shell.accepts("Grab", GLib.Variant("(si)", (key, 40))) for key in unsafe), f"{unsafe}"))
        safe = ["Tab", "<Shift>Tab", "<Control>Right", "Escape", "F1", "F12", "<Control><Shift>space", "<Alt>j"]
        granted = [shell.accepts("Grab", GLib.Variant("(si)", (key, 50 + number))) for number, key in enumerate(safe)]
        rows.append(("Access", "Pith's own chords are grabbed", all(granted), f"{granted}"))
        for number in range(len(safe)):
            shell.ungrab(50 + number)
        press = lambda key, modifiers: shell.accepts("Press", GLib.Variant("(sas)", (key, modifiers)))
        outcomes = [press("Escape", []), press("Right", ["Control_L"]), press("a", []), press("Delete", []), press("Return", []), press("Right", ["Alt_L"]), press("Tab", ["Meta_L"])]
        rows.append(("Access", "Press only types keys Pith took", outcomes == [True, True, False, False, False, False, False], f"{outcomes}"))
        bus.evaluate("globalThis.pithSeen = []; global.display.connect('accelerator-activated', (d, a) => globalThis.pithSeen.push(a)); 1")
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
    rows += probe_rows(options.probe, bus, keyboard)
    rows += ghost_rows(options.ghost, bus, scratch)
    rows += keys_rows(options.keys, options.probe, bus, keyboard)
    return rows


def main():
    require_session()
    parser = argparse.ArgumentParser()
    parser.add_argument(CI_FLAG, action="store_true", required=True)
    parser.add_argument("--phase", choices=PHASES, required=True)
    parser.add_argument("--probe", required=True)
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
