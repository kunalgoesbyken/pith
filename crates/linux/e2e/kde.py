import argparse
import contextlib
import os
import pathlib
import subprocess
import sys
import tempfile
import time

import harness
import wayland

CI_FLAG = "--ci-runner"
SESSION_FLAG = "PITH_E2E_KDE"
FIXTURE_ARGS = ["3.0", "textview"]
FIXTURE_WIDTH = 480
FIXTURE_HEIGHT = 160
SCREEN_WIDTH = 1280
SCREEN_HEIGHT = 800
TAB_CODE = 15
X_CODE = 45
GHOST_TEXT = " ghost words after the caret"
SHOT_SECONDS = 30
SETTLE_SECONDS = 1.0
KEYS_SECONDS = 15.0
SHOTS_ENV = "PITH_E2E_SHOTS"


def require_session():
    if (
        os.environ.get("CI") != "true"
        or os.environ.get(SESSION_FLAG) != "1"
        or CI_FLAG not in sys.argv
        or not os.environ.get("WAYLAND_DISPLAY")
    ):
        sys.exit(
            f"refusing to inject input: needs CI=true, {CI_FLAG} and the "
            f"compositor kde.sh started ({SESSION_FLAG})"
        )


def run_line(command):
    return subprocess.run(command, capture_output=True, text=True).stdout.strip()


def press(fakekey, *codes):
    require_session()
    steps = [f"{state}:{code}" for code in codes for state in ("down", "up")]
    subprocess.run([fakekey, *steps], check=True)


def screenshot_interface():
    asked = subprocess.run(
        [
            "dbus-send",
            "--session",
            "--print-reply",
            "--dest=org.kde.KWin",
            "/Compositor",
            "org.freedesktop.DBus.Properties.GetAll",
            "string:org.kde.kwin.Compositing",
        ],
        capture_output=True,
        text=True,
    )
    return f"Compositing: {asked.stdout} {asked.stderr}"


def screenshot(path):
    taken = subprocess.run(
        ["spectacle", "--background", "--nonotify", "--fullscreen", "--output", str(path)],
        env=dict(
            os.environ,
            QT_QPA_PLATFORM="wayland",
            KDE_FULL_SESSION="true",
            KDE_SESSION_VERSION="6",
        ),
        capture_output=True,
        text=True,
        timeout=SHOT_SECONDS,
    )
    if taken.returncode != 0 or not pathlib.Path(path).exists():
        raise RuntimeError(
            f"spectacle exit {taken.returncode}: {taken.stdout} {taken.stderr} {screenshot_interface()}"
        )


def region(source, rect, path):
    box = f"{rect['width']}x{rect['height']}+{rect['x']}+{rect['y']}"
    subprocess.run(["magick", str(source), "-crop", box, "+repage", str(path)], check=True)


def differs(before, after):
    compared = subprocess.run(
        ["magick", "compare", "-metric", "AE", str(before), str(after), "null:"],
        capture_output=True,
        text=True,
    )
    return int(float(compared.stderr.split()[0])) > 0


def save_shot(name, source):
    directory = os.environ.get(SHOTS_ENV)
    if directory:
        pathlib.Path(directory).mkdir(parents=True, exist_ok=True)
        subprocess.run(["cp", str(source), f"{directory}/{name}.png"], check=False)


def parse_frame(text):
    parts = text.split(",")
    if len(parts) != 4:
        return None
    x, y, width, height = (int(part) for part in parts)
    return {"x": x, "y": y, "width": width, "height": height}


class Fixture:
    def __init__(self, frame_binary):
        self.process = subprocess.Popen(
            [sys.executable, harness.GTK_FIXTURE, *FIXTURE_ARGS]
        )
        found = subprocess.run(
            [frame_binary], capture_output=True, text=True, timeout=harness.WINDOW_SECONDS
        )
        self.frame = parse_frame(found.stdout.strip()) if found.returncode == 0 else None
        self.reported = found.stdout.strip() or found.stderr.strip()

    def stop(self):
        self.process.kill()
        self.process.wait()


@contextlib.contextmanager
def fixture(frame_binary):
    started = Fixture(frame_binary)
    try:
        yield started
    finally:
        started.stop()


def frame_rows(frame_binary):
    with fixture(frame_binary) as app:
        frame = app.frame
        sized = (
            frame is not None
            and FIXTURE_WIDTH <= frame["width"] <= FIXTURE_WIDTH + 100
            and FIXTURE_HEIGHT <= frame["height"] <= FIXTURE_HEIGHT + 100
        )
        placed = (
            frame is not None
            and 0 <= frame["x"] <= SCREEN_WIDTH - frame["width"]
            and 0 <= frame["y"] <= SCREEN_HEIGHT - frame["height"]
        )
        return [
            ("KWin", "the focused window frame has the fixture size", sized, app.reported),
            ("KWin", "the focused window frame is on the screen", placed, app.reported),
        ]


def probe_rows(probe_binary, frame_binary, fakekey):
    with fixture(frame_binary) as app:
        if app.frame is None:
            return [("GTK 3", "fixture window", False, app.reported)]
        probe = harness.Probe(probe_binary, "--allow-accessibility")
        try:
            table = harness.Table("GTK 3 on KWin", probe)
            table.step(
                "field is read",
                lambda: press(fakekey, X_CODE),
                lambda snapshot: snapshot["before"].endswith("x"),
            )
            table.step(
                f"caret is inside the window at {app.frame['x']},{app.frame['y']}",
                lambda: None,
                lambda snapshot: wayland.caret_inside(snapshot, app.frame),
            )
            return table.rows
        finally:
            probe.stop()


@contextlib.contextmanager
def launched(ghost_binary, caret):
    process = subprocess.Popen(
        [ghost_binary, "inline", caret, GHOST_TEXT],
        stderr=subprocess.PIPE,
        text=True,
    )
    try:
        yield process, process.stderr.readline().strip() == "shown"
    finally:
        process.kill()
        process.wait()


def ghost_rows(ghost_binary, frame_binary):
    with fixture(frame_binary) as app:
        if app.frame is None:
            return [("Overlay", "fixture window", False, app.reported)]
        field = app.frame
        caret = f"{field['x'] + wayland.CARET_OFFSET},{field['y'] + wayland.CARET_TOP},1,{wayland.CARET_HEIGHT}"
        target = {
            "x": field["x"] + wayland.CARET_OFFSET,
            "y": field["y"] + wayland.CARET_TOP,
            "width": wayland.GHOST_WIDTH,
            "height": wayland.CARET_HEIGHT,
        }
        rows = []
        with launched(ghost_binary, caret) as (_, mapped):
            rows.append(("Overlay", "kwin maps the layer surface", mapped, f"mapped={mapped}"))
        try:
            with tempfile.TemporaryDirectory() as scratch:
                root = pathlib.Path(scratch)
                screenshot(root / "bare-full.png")
                region(root / "bare-full.png", target, root / "bare.png")
                with launched(ghost_binary, caret) as (_, mapped):
                    time.sleep(SETTLE_SECONDS)
                    screenshot(root / "shown-full.png")
                    region(root / "shown-full.png", target, root / "shown.png")
                    save_shot("kde-ghost", root / "shown-full.png")
                    rows.append(
                        (
                            "Overlay",
                            "ghost draws over a window",
                            mapped and differs(root / "bare.png", root / "shown.png"),
                            f"mapped={mapped} region={target}",
                        )
                    )
        except Exception as error:
            rows.append(("Overlay", "ghost draws over a window", False, repr(error)))
        return rows


def keys_rows(keys_binary, probe_binary, frame_binary, fakekey):
    rows = []
    for mode in ("consume", "replay"):
        with fixture(frame_binary) as app:
            if app.frame is None:
                rows.append(("Keys", mode, False, app.reported))
                continue
            probe = harness.Probe(probe_binary, "--allow-accessibility")
            keys = wayland.Keys(keys_binary, mode)
            try:
                if not keys.ready:
                    rows.append(("Keys", f"{mode}: tab is bound", False, "keys example did not bind tab"))
                    continue
                press(fakekey, TAB_CODE)
                seen = wayland.wait_for(lambda: keys.process.stdout.readline().strip(), KEYS_SECONDS)
                released = wayland.wait_for(lambda: keys.process.stdout.readline().strip(), KEYS_SECONDS)
                press(fakekey, TAB_CODE)
                again = wayland.wait_for(lambda: keys.process.stdout.readline().strip(), KEYS_SECONDS)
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
                        f"{mode}: the key is bound again after the first press",
                        bool(again) and again.startswith("key Some"),
                        f"{again!r}",
                    )
                )
                if mode == "consume":
                    press(fakekey, X_CODE)
                    after = probe.wait(lambda snapshot: snapshot["before"].endswith("x"))
                    text = after["before"] if after else None
                    rows.append(
                        (
                            "Keys",
                            "consume: the app does not get the tab",
                            text is not None and wayland.TAB not in text,
                            f"field text {text!r}",
                        )
                    )
            finally:
                keys.stop()
                probe.stop()
    return rows


def support_rows(binary):
    supported = run_line([binary])
    return [("Support", "KDE Plasma is supported", supported == "supported", supported)]


def section(name, produce):
    try:
        return produce()
    except Exception as error:
        return [(name, "section ran", False, repr(error))]


def main():
    require_session()
    parser = argparse.ArgumentParser()
    parser.add_argument(CI_FLAG, action="store_true", required=True)
    for name in ("probe", "ghost", "keys", "support", "frame", "fakekey"):
        parser.add_argument(f"--{name}", required=True)
    options = parser.parse_args()
    rows = []
    rows += section("Support", lambda: support_rows(options.support))
    rows += section("KWin", lambda: frame_rows(options.frame))
    rows += section(
        "GTK 3", lambda: probe_rows(options.probe, options.frame, options.fakekey)
    )
    rows += section("Overlay", lambda: ghost_rows(options.ghost, options.frame))
    rows += section(
        "Keys",
        lambda: keys_rows(options.keys, options.probe, options.frame, options.fakekey),
    )
    harness.report(rows)
    sys.exit(0 if all(ok is not False for _, _, ok, _ in rows) else 1)


if __name__ == "__main__":
    main()
