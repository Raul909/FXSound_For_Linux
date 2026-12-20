#!/usr/bin/env python3
"""A desktop's half of the Background portal, for tests/flatpak-smoke.sh.

xdg-desktop-portal itself is the real one: it takes FXSound's request, checks
the permission store and rewrites the command into `flatpak run ...`. It then
asks the desktop's backend (GNOME's or KDE's on a desktop) to write the
autostart entry, and that is the part played here. It writes the entry the
way xdg-desktop-portal-gnome does.

Usage: portal-stub.py   (on the session bus, until killed)
"""
import os
import shlex

from gi.repository import Gio, GLib

NAME = "org.freedesktop.impl.portal.desktop.fxsoundtest"
PATH = "/org/freedesktop/portal/desktop"
XML = """
<node>
  <interface name="org.freedesktop.impl.portal.Background">
    <method name="GetAppState">
      <arg type="a{sv}" name="apps" direction="out"/>
    </method>
    <method name="NotifyBackground">
      <arg type="o" name="handle" direction="in"/>
      <arg type="s" name="app_id" direction="in"/>
      <arg type="s" name="name" direction="in"/>
      <arg type="u" name="response" direction="out"/>
      <arg type="a{sv}" name="results" direction="out"/>
    </method>
    <method name="EnableAutostart">
      <arg type="s" name="app_id" direction="in"/>
      <arg type="b" name="enable" direction="in"/>
      <arg type="as" name="commandline" direction="in"/>
      <arg type="u" name="flags" direction="in"/>
      <arg type="b" name="result" direction="out"/>
    </method>
  </interface>
</node>
"""


def enable_autostart(app_id, enable, commandline):
    """Returns whether the app now starts at login, as GNOME's and KDE's do:
    False after removing the entry."""
    folder = os.path.join(GLib.get_user_config_dir(), "autostart")
    path = os.path.join(folder, app_id + ".desktop")
    if not enable:
        try:
            os.unlink(path)
        except FileNotFoundError:
            pass
        print(f"portal-stub: removed {path}", flush=True)
        return False
    os.makedirs(folder, exist_ok=True)
    with open(path, "w") as f:
        f.write(
            "[Desktop Entry]\n"
            "Type=Application\n"
            f"Name={app_id}\n"
            f"Exec={shlex.join(commandline)}\n"
            f"X-Flatpak={app_id}\n"
        )
    print(f"portal-stub: wrote {path}: {shlex.join(commandline)}", flush=True)
    return True


def on_call(_conn, _sender, _path, _iface, method, params, invocation):
    if method == "GetAppState":
        invocation.return_value(GLib.Variant("(a{sv})", ({},)))
    elif method == "NotifyBackground":
        # 1: allow it to keep running in the background.
        invocation.return_value(GLib.Variant("(ua{sv})", (0, {"result": GLib.Variant("u", 1)})))
    elif method == "EnableAutostart":
        app_id, enable, commandline, _flags = params.unpack()
        invocation.return_value(GLib.Variant("(b)", (enable_autostart(app_id, enable, commandline),)))


def main():
    info = Gio.DBusNodeInfo.new_for_xml(XML)
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    bus.register_object(PATH, info.interfaces[0], on_call, None, None)
    loop = GLib.MainLoop()

    def acquired(*_):
        print(f"portal-stub: serving {NAME}", flush=True)

    def lost(*_):
        print(f"portal-stub: could not own {NAME}", flush=True)
        loop.quit()

    Gio.bus_own_name_on_connection(bus, NAME, Gio.BusNameOwnerFlags.NONE, acquired, lost)
    loop.run()


if __name__ == "__main__":
    main()
