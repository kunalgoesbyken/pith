import threading

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

SERVICE = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
INTERFACE = "org.freedesktop.portal.Settings"
NAMESPACE = "org.freedesktop.appearance"
KEY = "color-scheme"
OWN_SECONDS = 20.0
CALL_MS = 5000
XML = """
<node>
  <interface name="org.freedesktop.portal.Settings">
    <method name="Read">
      <arg direction="in" type="s"/>
      <arg direction="in" type="s"/>
      <arg direction="out" type="v"/>
    </method>
    <signal name="SettingChanged">
      <arg type="s"/>
      <arg type="s"/>
      <arg type="v"/>
    </signal>
  </interface>
</node>
"""


def loop():
    thread = threading.Thread(target=GLib.MainLoop().run, daemon=True)
    thread.start()


class Settings:
    def __init__(self, scheme):
        self.scheme = scheme
        self.connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        interface = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]

        def call(_connection, _sender, _path, _interface, method, parameters, invocation):
            if method == "Read" and tuple(parameters.unpack()) == (NAMESPACE, KEY):
                invocation.return_value(
                    GLib.Variant("(v)", (GLib.Variant("v", GLib.Variant("u", self.scheme)),))
                )
            else:
                invocation.return_dbus_error("org.freedesktop.portal.Error.NotFound", "no such setting")

        self.registration = self.connection.register_object(PATH, interface, call, None, None)
        self.owner = Gio.bus_own_name_on_connection(
            self.connection, SERVICE, Gio.BusNameOwnerFlags.NONE, None, None
        )

    def change(self, scheme):
        self.scheme = scheme
        self.connection.emit_signal(
            None,
            PATH,
            INTERFACE,
            "SettingChanged",
            GLib.Variant("(ssv)", (NAMESPACE, KEY, GLib.Variant("u", scheme))),
        )

    def stop(self):
        Gio.bus_unown_name(self.owner)
        self.connection.unregister_object(self.registration)


def owned(connection, name):
    return connection.call_sync(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        GLib.Variant("(s)", (name,)),
        GLib.VariantType("(b)"),
        Gio.DBusCallFlags.NONE,
        CALL_MS,
        None,
    ).unpack()[0]
