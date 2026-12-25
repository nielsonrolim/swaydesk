"""O BlueZ falso do headless-output-gone: um adaptador ligado, buscando, e um aparelho novo. O Pair fica sem resposta
até o SIGUSR1, e aí falha. Uso: num barramento que o DBUS_SESSION_BUS_ADDRESS aponta (o popup o lê como o do
sistema)."""
import signal

from gi.repository import Gio, GLib

XML = """<node>
<interface name="org.freedesktop.DBus.ObjectManager">
  <method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>
</interface>
<interface name="org.bluez.Adapter1"><method name="StartDiscovery"/><method name="StopDiscovery"/></interface>
<interface name="org.bluez.Device1"><method name="Pair"/><method name="Connect"/></interface>
<interface name="org.bluez.AgentManager1">
  <method name="RegisterAgent"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
  <method name="RequestDefaultAgent"><arg type="o" direction="in"/></method>
  <method name="UnregisterAgent"><arg type="o" direction="in"/></method>
</interface>
</node>"""
info = {i.name: i for i in Gio.DBusNodeInfo.new_for_xml(XML).interfaces}
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
pairing = []


def v(kind, value):
    return GLib.Variant(kind, value)


OBJECTS = {
    "/org/bluez/hci0": {"org.bluez.Adapter1": {
        "Powered": v("b", True), "Discovering": v("b", True), "Alias": v("s", "test"), "Address": v("s", "00:00:00:00:00:01")}},
    "/org/bluez/hci0/dev_00_00_00_00_00_02": {"org.bluez.Device1": {
        "Adapter": v("o", "/org/bluez/hci0"), "Address": v("s", "00:00:00:00:00:02"), "Alias": v("s", "Test headset"),
        "Name": v("s", "Test headset"), "Icon": v("s", "audio-headset"), "Paired": v("b", False),
        "Connected": v("b", False), "Trusted": v("b", False), "RSSI": v("n", -40)}},
}


def call(_c, _s, _p, _i, method, _params, inv):
    print(method, flush=True)
    if method == "GetManagedObjects":
        inv.return_value(v("(a{oa{sa{sv}}})", (OBJECTS,)))
    elif method == "Pair":
        pairing.append(inv)
    else:
        inv.return_value(None)


def fail():
    while pairing:
        pairing.pop().return_dbus_error("org.bluez.Error.AuthenticationFailed", "Authentication Failed")
    return True


bus.register_object("/", info["org.freedesktop.DBus.ObjectManager"], call)
bus.register_object("/org/bluez", info["org.bluez.AgentManager1"], call)
for path, interfaces in OBJECTS.items():
    for name in interfaces:
        bus.register_object(path, info[name], call)
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, fail)
Gio.bus_own_name_on_connection(bus, "org.bluez", 0, lambda *_a: print("ready", flush=True), None)
GLib.MainLoop().run()
