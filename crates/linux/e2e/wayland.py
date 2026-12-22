import argparse
import contextlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time

import harness
import portal

CI_FLAG = "--ci-runner"
SESSION_FLAG = "PITH_E2E_WAYLAND"
FIXTURE_TITLE = "pith-gtk3-textview"
TYPED = "The quick brown fox jumps over the lazy dog"
PRIMER = " "
TAB = "\t"
GHOST_TEXT = " ghost words after the caret"
GHOST_REACH = 30
GHOST_SECONDS = 20.0
KEYS_SECONDS = 15.0
SETTLE_SECONDS = 1.0
KEYMAP_MS = "150"
POLL_SECONDS = 0.1
CARET_OFFSET = 20
CARET_TOP = 60
CARET_HEIGHT = 20
GHOST_WIDTH = 360
SHOTS_ENV = "PITH_E2E_SHOTS"
SCHEME_CARET = "100,500,1,20"
SCHEME_REGION = {"x": 100, "y": 500, "width": GHOST_WIDTH, "height": CARET_HEIGHT}
BRIGHT_INK = 0.3
SCHEMES = (
    (1, "the dark scheme draws light ink", True),
    (2, "the light scheme draws dark ink", False),
    (0, "no preference draws dark ink", False),
    (None, "no portal draws dark ink", False),
)


def require_session():
    if (
        os.environ.get("CI") != "true"
        or os.environ.get(SESSION_FLAG) != "1"
        or CI_FLAG not in sys.argv
        or not os.environ.get("WAYLAND_DISPLAY")
        or not os.environ.get("SWAYSOCK")
    ):
        sys.exit(
            f"refusing to inject input: needs CI=true, {CI_FLAG} and the "
            f"compositor wayland.sh started ({SESSION_FLAG})"
        )


def wait_for(produce, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = produce()
        if value:
            return value
        time.sleep(POLL_SECONDS)
    return None


def swaymsg(*args):
    return subprocess.run(
        ["swaymsg", *args], capture_output=True, text=True, check=True
    ).stdout


def windows(node):
    if node.get("pid") and node.get("type") in ("con", "floating_con"):
        yield node
    for child in node.get("nodes", []) + node.get("floating_nodes", []):
        yield from windows(child)


def fixture_window():
    tree = json.loads(swaymsg("-t", "get_tree"))
    for node in windows(tree):
        if node.get("name") == FIXTURE_TITLE:
            rect = node["rect"]
            return {
                key: rect[key] for key in ("x", "y", "width", "height")
            }
    return None


def type_text(text):
    require_session()
    subprocess.run(["wtype", "-s", KEYMAP_MS, "-d", "40", "--", text], check=True)


def press(key):
    require_session()
    subprocess.run(["wtype", "-s", KEYMAP_MS, "-k", key, "-s", KEYMAP_MS], check=True)


def crop(region, path):
    box = f"{region['x']},{region['y']} {region['width']}x{region['height']}"
    subprocess.run(["grim", "-g", box, str(path)], check=True)


def differs(before, after):
    compared = subprocess.run(
        ["compare", "-metric", "AE", str(before), str(after), "null:"],
        capture_output=True,
        text=True,
    )
    return int(float(compared.stderr.split()[0])) > 0


def peak(path):
    measured = subprocess.run(
        ["convert", str(path), "-colorspace", "Gray", "-format", "%[fx:maxima]", "info:"],
        capture_output=True,
        text=True,
        check=True,
    )
    return float(measured.stdout)


def screenshot(name):
    directory = os.environ.get(SHOTS_ENV)
    if directory:
        pathlib.Path(directory).mkdir(parents=True, exist_ok=True)
        subprocess.run(["grim", f"{directory}/{name}.png"])


class Fixture:
    def __init__(self):
        self.process = subprocess.Popen(
            [sys.executable, harness.GTK_FIXTURE, "3.0", "textview"]
        )
        self.window = wait_for(fixture_window, harness.WINDOW_SECONDS)

    def stop(self):
        self.process.kill()
        self.process.wait()


@contextlib.contextmanager
def fixture():
    started = Fixture()
    try:
        yield started
    finally:
        started.stop()


def caret_inside(snapshot, window):
    rect = harness.caret(snapshot)
    return (
        rect is not None
        and rect["height"] > 0
        and window["x"] <= rect["x"] <= window["x"] + window["width"]
        and window["y"] <= rect["y"] <= window["y"] + window["height"]
    )


def probe_rows(binary):
    rows = []
    with fixture() as app:
        if app.window is None:
            return [("GTK 3", "fixture window", False, "no window in the sway tree")]
        probe = harness.Probe(binary, "--allow-accessibility")
        try:
            table = harness.Table("GTK 3 on sway", probe)
            probe.wait(lambda snapshot: snapshot["app"] == harness.HOSTED_APP)
            table.step(
                "field is read",
                lambda: type_text(PRIMER + TYPED),
                lambda snapshot: snapshot["before"].endswith(TYPED),
            )
            table.step(
                f"caret is inside the window at {app.window['x']},{app.window['y']}",
                lambda: None,
                lambda snapshot: caret_inside(snapshot, app.window),
            )
            rows.extend(table.rows)
        finally:
            probe.stop()
    return rows


def ghost_rows(binary):
    rows = []
    with fixture() as app:
        if app.window is None:
            return [("Overlay", "fixture window", False, "no window in the sway tree")]
        field = app.window
        caret = f"{field['x'] + CARET_OFFSET},{field['y'] + CARET_TOP},1,{CARET_HEIGHT}"
        region = {
            "x": field["x"] + CARET_OFFSET,
            "y": field["y"] + CARET_TOP,
            "width": GHOST_WIDTH,
            "height": CARET_HEIGHT,
        }
        with tempfile.TemporaryDirectory() as scratch:
            bare = pathlib.Path(scratch) / "bare.png"
            shown = pathlib.Path(scratch) / "shown.png"
            crop(region, bare)
            for label, fullscreen in (("over a window", False), ("over a fullscreen window", True)):
                if fullscreen:
                    swaymsg("fullscreen", "enable")
                    time.sleep(SETTLE_SECONDS)
                    fullscreen_region = dict(region, x=0, y=CARET_TOP)
                    crop(fullscreen_region, bare)
                    placed = f"{fullscreen_region['x']},{fullscreen_region['y']},1,{CARET_HEIGHT}"
                    target = fullscreen_region
                else:
                    placed = caret
                    target = region
                process = subprocess.Popen(
                    [binary, "inline", placed, GHOST_TEXT],
                    stderr=subprocess.PIPE,
                    text=True,
                )
                try:
                    ready = process.stderr.readline().strip() == "shown"
                    time.sleep(SETTLE_SECONDS)
                    crop(target, shown)
                    screenshot(f"ghost-{'fullscreen' if fullscreen else 'window'}")
                    rows.append(
                        (
                            "Overlay",
                            f"ghost draws {label}",
                            ready and differs(bare, shown),
                            f"ready={ready} region={target}",
                        )
                    )
                finally:
                    process.kill()
                    process.wait()
    return rows


def scheme_rows(binary):
    rows = []
    for scheme, label, bright in SCHEMES:
        settings = None
        if scheme is not None:
            settings = portal.Settings(scheme)
            if not wait_for(
                lambda: portal.owned(settings.connection, portal.SERVICE), harness.WAIT_SECONDS
            ):
                rows.append(("Appearance", label, False, "the portal stand-in did not start"))
                settings.stop()
                continue
        try:
            with tempfile.TemporaryDirectory() as scratch:
                shown = pathlib.Path(scratch) / "shown.png"
                process = subprocess.Popen(
                    [binary, "inline", SCHEME_CARET, GHOST_TEXT],
                    stderr=subprocess.PIPE,
                    text=True,
                )
                try:
                    ready = process.stderr.readline().strip() == "shown"
                    time.sleep(SETTLE_SECONDS)
                    crop(SCHEME_REGION, shown)
                    screenshot(f"scheme-{scheme}")
                    brightest = peak(shown)
                    rows.append(
                        (
                            "Appearance",
                            label,
                            ready and (brightest > BRIGHT_INK) == bright,
                            f"ready={ready} brightest pixel {brightest:.2f}",
                        )
                    )
                finally:
                    process.kill()
                    process.wait()
        finally:
            if settings is not None:
                settings.stop()
                wait_for(
                    lambda: not portal.owned(settings.connection, portal.SERVICE),
                    harness.WAIT_SECONDS,
                )
    return rows


class Keys:
    def __init__(self, binary, mode):
        self.process = subprocess.Popen(
            [binary, mode],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        self.ready = self.process.stderr.readline().strip() == "ready"

    def lines(self):
        return self.process.stdout

    def stop(self):
        self.process.kill()
        self.process.wait()


def keys_rows(binary, probe_binary):
    rows = []
    for mode in ("consume", "replay"):
        with fixture() as app:
            if app.window is None:
                rows.append(("Keys", mode, False, "no window in the sway tree"))
                continue
            probe = harness.Probe(probe_binary, "--allow-accessibility")
            keys = Keys(binary, mode)
            try:
                if not keys.ready:
                    rows.append(("Keys", f"{mode}: tab is bound", False, "keys example did not bind tab"))
                    continue
                probe.wait(lambda snapshot: snapshot["before"] == "")
                press("Tab")
                seen = wait_for(lambda: keys.process.stdout.readline().strip(), KEYS_SECONDS)
                released = wait_for(lambda: keys.process.stdout.readline().strip(), KEYS_SECONDS)
                time.sleep(SETTLE_SECONDS)
                type_text("x")
                after = probe.wait(lambda snapshot: snapshot["before"].endswith("x"))
                text = after["before"] if after else None
                got_tab = text is not None and TAB in text
                rows.append(
                    (
                        "Keys",
                        f"{mode}: the press reaches pith",
                        bool(seen) and seen.startswith("key Some"),
                        f"{seen!r} then {released!r}",
                    )
                )
                rows.append(
                    (
                        "Keys",
                        f"{mode}: the app {'gets' if mode == 'replay' else 'does not get'} the tab",
                        got_tab == (mode == "replay"),
                        f"field text {text!r}",
                    )
                )
            finally:
                keys.stop()
                probe.stop()
    return rows


def killed_rows(binary, probe_binary):
    with fixture() as app:
        if app.window is None:
            return [("Keys", "killed pith", False, "no window in the sway tree")]
        probe = harness.Probe(probe_binary, "--allow-accessibility")
        keys = Keys(binary, "consume")
        try:
            if not keys.ready:
                return [("Keys", "killed pith: tab is bound", False, "keys example did not bind tab")]
            probe.wait(lambda snapshot: snapshot["before"] == "")
            keys.process.kill()
            keys.process.wait()
            press("Tab")
            time.sleep(SETTLE_SECONDS)
            press("Tab")
            type_text("x")
            after = probe.wait(lambda snapshot: snapshot["before"].endswith("x"))
            text = after["before"] if after else None
            return [
                (
                    "Keys",
                    "a killed pith leaves one dead tab and then gives it back",
                    text is not None and text.count(TAB) == 1,
                    f"field text {text!r}",
                )
            ]
        finally:
            keys.stop()
            probe.stop()


def refusal_rows(binary):
    rows = []
    gone = subprocess.run(
        [binary],
        env=dict(os.environ, WAYLAND_DISPLAY="wayland-missing"),
        capture_output=True,
        text=True,
    ).stdout.strip()
    rows.append(
        (
            "Refusal",
            "an unreachable compositor is named",
            "could not reach the Wayland compositor" in gone,
            gone,
        )
    )
    supported = subprocess.run([binary], capture_output=True, text=True).stdout.strip()
    rows.append(("Refusal", "sway is supported", supported == "supported", supported))
    bare = subprocess.run(
        [binary], env=dict(os.environ, PATH=""), capture_output=True, text=True
    ).stdout.strip()
    rows.append(
        (
            "Refusal",
            "a missing dbus-send is named",
            "dbus-send is not installed" in bare,
            bare,
        )
    )
    return rows


def main():
    require_session()
    parser = argparse.ArgumentParser()
    parser.add_argument(CI_FLAG, action="store_true", required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--ghost", required=True)
    parser.add_argument("--keys", required=True)
    parser.add_argument("--support", required=True)
    options = parser.parse_args()
    portal.loop()
    rows = []
    rows += refusal_rows(options.support)
    rows += probe_rows(options.probe)
    rows += ghost_rows(options.ghost)
    rows += scheme_rows(options.ghost)
    rows += keys_rows(options.keys, options.probe)
    rows += killed_rows(options.keys, options.probe)
    harness.report(rows)
    sys.exit(0 if all(ok is not False for _, _, ok, _ in rows) else 1)


if __name__ == "__main__":
    main()
