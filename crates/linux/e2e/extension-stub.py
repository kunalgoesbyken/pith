import subprocess
import sys
import threading
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

NAME = "org.pith.Shell"
PATH = "/org/pith/Shell"
CALL_MS = 5000
OWN_SECONDS = 20.0
POLL_SECONDS = 0.1
NO_VERSION = "none"
XML = """
<node>
  <interface name="org.pith.Shell">
    {methods}
  </interface>
</node>
"""
VERSION_METHOD = '<method name="Version"><arg type="u" direction="out" name="version"/></method>'


def owned(connection):
    return connection.call_sync(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        GLib.Variant("(s)", (NAME,)),
        GLib.VariantType("(b)"),
        Gio.DBusCallFlags.NONE,
        CALL_MS,
        None,
    ).unpack()[0]


def main():
    version, support = sys.argv[1], sys.argv[2]
    connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    methods = "" if version == NO_VERSION else VERSION_METHOD
    interface = Gio.DBusNodeInfo.new_for_xml(XML.format(methods=methods)).interfaces[0]

    def call(_connection, _sender, _path, _interface, _method, _parameters, invocation):
        invocation.return_value(GLib.Variant("(u)", (int(version),)))

    connection.register_object(PATH, interface, call, None, None)
    Gio.bus_own_name_on_connection(connection, NAME, Gio.BusNameOwnerFlags.NONE, None, None)
    threading.Thread(target=GLib.MainLoop().run, daemon=True).start()
    deadline = time.monotonic() + OWN_SECONDS
    while not owned(connection) and time.monotonic() < deadline:
        time.sleep(POLL_SECONDS)
    done = subprocess.run([support], capture_output=True, text=True)
    print(done.stdout.strip())


if __name__ == "__main__":
    main()
