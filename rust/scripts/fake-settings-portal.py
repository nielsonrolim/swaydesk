#!/usr/bin/env python3
"""Um xdg-desktop-portal de mentira, só com o Settings, para os testes: entrega ao GTK o org.gnome.desktop.interface do
GSettings e avisa cada troca, como o da sessão. Com o nome no barramento, cria o arquivo do primeiro argumento."""

import pathlib
import sys

from gi.repository import Gio, GLib

XML = """<node><interface name="org.freedesktop.portal.Settings">
<property name="version" type="u" access="read"/>
<method name="ReadAll"><arg type="as" direction="in"/><arg type="a{sa{sv}}" direction="out"/></method>
<method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
<method name="ReadOne"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
<signal name="SettingChanged"><arg type="s"/><arg type="s"/><arg type="v"/></signal>
</interface></node>"""
PATH, IFACE = "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings"
NAMESPACE, APPEARANCE = "org.gnome.desktop.interface", "org.freedesktop.appearance"

settings = Gio.Settings.new(NAMESPACE)
keys = settings.props.settings_schema.list_keys()


def color_scheme():
    scheme = settings.get_string("color-scheme")
    return GLib.Variant("u", {"prefer-dark": 1, "prefer-light": 2}.get(scheme, 0))


def read(namespace, key):
    if namespace == APPEARANCE and key == "color-scheme":
        return color_scheme()
    return settings.get_value(key) if namespace == NAMESPACE and key in keys else None


def call(_connection, _sender, _path, _iface, method, params, invocation):
    if method == "ReadAll":
        values = {NAMESPACE: {key: settings.get_value(key) for key in keys},
                  APPEARANCE: {"color-scheme": color_scheme()}}
        invocation.return_value(GLib.Variant("(a{sa{sv}})", (values,)))
        return
    value = read(*params.unpack())
    if value is None:
        invocation.return_dbus_error("org.freedesktop.portal.Error.NotFound", "no such setting")
        return
    # O Read, o antigo, devolve o valor dentro de mais um variant
    invocation.return_value(GLib.Variant("(v)", (GLib.Variant("v", value) if method == "Read" else value,)))


def serve(connection, _name):
    connection.register_object(PATH, Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], call,
                               lambda *_: GLib.Variant("u", 2), None)

    def changed(_settings, key):
        for namespace in [NAMESPACE] + ([APPEARANCE] if key == "color-scheme" else []):
            connection.emit_signal(None, PATH, IFACE, "SettingChanged",
                                   GLib.Variant("(ssv)", (namespace, key, read(namespace, key))))

    settings.connect("changed", changed)


for key in keys:
    settings.get_value(key)  # o GSettings só avisa de uma chave já lida
Gio.bus_own_name(Gio.BusType.SESSION, "org.freedesktop.portal.Desktop", Gio.BusNameOwnerFlags.NONE, serve,
                 lambda *_: pathlib.Path(sys.argv[1]).touch(), None)
GLib.MainLoop().run()
