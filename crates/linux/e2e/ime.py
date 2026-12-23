import argparse
import os
import pathlib
import subprocess
import sys
import time

import harness
import inject
from app import wait_for

READY_SECONDS = 20.0
SETTLE_SECONDS = 0.6
COMPOSING = "hangul"
FCITX_PROFILE = """[Groups/0]
Name=Default
Default Layout=us
DefaultIM=keyboard-us

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=hangul
Layout=

[GroupOrder]
0=Default
"""


def output(*command):
    done = subprocess.run(command, capture_output=True, text=True)
    return done.stdout.strip() if done.returncode == 0 else None


def owned(name):
    reply = output(
        "dbus-send",
        "--session",
        "--print-reply",
        "--dest=org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus.NameHasOwner",
        f"string:{name}",
    )
    return bool(reply) and reply.endswith("true")


class IBus:
    plain = "xkb:us::eng"

    def start(self):
        return subprocess.Popen(["ibus-daemon", "--replace", "--xim"])

    def select(self, name):
        subprocess.run(["ibus", "engine", name], check=True)

    def current(self):
        return output("ibus", "engine")

    def ready(self):
        return self.current()


class Fcitx:
    service = "org.fcitx.Fcitx5"
    plain = "keyboard-us"

    def start(self):
        directory = pathlib.Path.home() / ".config" / "fcitx5"
        directory.mkdir(parents=True, exist_ok=True)
        (directory / "profile").write_text(FCITX_PROFILE)
        os.environ.update(GTK_IM_MODULE="xim", XMODIFIERS="@im=fcitx")
        return subprocess.Popen(["fcitx5", "--replace"])

    def select(self, name):
        subprocess.run(["fcitx5-remote", "-s", name], check=True)

    def current(self):
        if not owned(self.service):
            return None
        return output("fcitx5-remote", "-n")

    def ready(self):
        return owned(self.service)


METHODS = {"ibus": IBus, "fcitx": Fcitx}


def switch(method, name):
    method.select(name)
    reached = wait_for(lambda: method.current() == name, READY_SECONDS)
    time.sleep(SETTLE_SECONDS)
    return bool(reached)


def nudge():
    inject.press("Left", "Right")


def rows_for(label, method, probe_binary):
    rows = []
    process = method.start()
    try:
        if not wait_for(method.ready, READY_SECONDS):
            rows.append((label, "the input method starts", False, "no daemon"))
            return rows
        with harness.running(
            [sys.executable, harness.GTK_FIXTURE, "3.0", "entry"], probe_binary
        ) as probe:
            harness.find_window("pith-gtk3-entry")
            harness.type_text("Hello")
            probe.wait(lambda s: s["before"] == "Hello")
            started = wait_for(method.current, READY_SECONDS)
            rows.append((label, "the input method starts", bool(started), f"current {started!r}"))
            if not started:
                return rows
            table = harness.Table(label, probe)
            switched = switch(method, method.plain)
            table.step(
                "a plain layout does not count as composing",
                nudge,
                lambda s: s["before"] == "Hello" and s["composing"] is False,
            )
            switched = switch(method, COMPOSING) and switched
            table.step(
                "a typing input method counts as composing",
                nudge,
                lambda s: s["before"] == "Hello" and s["composing"] is True,
            )
            switched = switch(method, method.plain) and switched
            table.step(
                "switching back to a plain layout ends it",
                nudge,
                lambda s: s["before"] == "Hello" and s["composing"] is False,
            )
            table.record("the input method followed every switch", switched, label)
            rows += table.rows
    finally:
        process.kill()
        process.wait()
    return rows


def main():
    inject.require_ci()
    parser = argparse.ArgumentParser()
    parser.add_argument(inject.CI_FLAG, action="store_true", required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--method", choices=METHODS, required=True)
    options = parser.parse_args()
    rows = rows_for(options.method, METHODS[options.method](), options.probe)
    harness.report(rows)
    sys.exit(0 if all(ok is not False for _, _, ok, _ in rows) else 1)


if __name__ == "__main__":
    main()
