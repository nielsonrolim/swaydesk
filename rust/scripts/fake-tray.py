#!/usr/bin/python3
"""Itens de bandeja falsos para o headless-tray.sh (só no D-Bus privado do teste).

uso: fake-tray.py name|path|slow|broken|mute|watcher|late|themea|themeb|nofile|big|long|systheme|symbolic|svg|dotdot|slowact|fifo|zero|newicon|unowned|flood|anim|many|race|lagging|rotate|icons|white
  name     como o Qt/Electron: nome próprio, /StatusNotifierItem, IconName, Activate e um menu
  path     como o AppIndicator: registra só o caminho, IconPixmap, sem Activate; SIGUSR1 troca o ícone
  slow     por caminho; o Activate falha e o menu chega só depois de 3 s
  broken   por caminho; o GetLayout responde com erro
  late     por caminho; registra antes de exportar o objeto (o 1º GetAll falha)
  themea, themeb  por caminho; o mesmo IconName, cada um com o seu IconThemePath
  nofile   IconName com um caminho que não existe, e um IconPixmap
  big      IconPixmap de 22 e de 44 pixels
  white    como o path, com um ícone quase branco (um anel), como os feitos para barra escura
  long     o menu tem um texto muito comprido
  systheme IconThemePath de uma pasta vazia, com um IconName do tema do sistema
  symbolic IconThemePath com um ícone -symbolic vermelho
  svg      IconName com o caminho de um SVG de listas de meio pixel (só nítido se desenhado na escala)
  dotdot   IconThemePath escrito com "..", "//" e barra no fim, sem IconPixmap
  slowact  o Activate só responde, com erro, depois de 3,5 s
  fifo, zero  IconName com um FIFO, ou com o /dev/zero, e um IconPixmap
  newicon  IconThemePath; no SIGUSR1 grava um ícone novo e logo manda o NewIcon
  unowned  registra um nome que não é de ninguém (e que o D-Bus saberia ativar)
  flood    manda NewIcon sem parar
  anim     um pixmap novo a cada 100 ms
  many     registra doze itens de um programa só
  race     IconName de um SVG quebrado e lento de ler; logo depois grava um bom no lugar e manda o NewIcon
  lagging  o menu chega 1 s depois
  rotate   como um AppIndicator que desliga e religa o ícone: doze caminhos, um de cada vez, o anterior apagado
  icons    o menu tem ícones nas linhas: um PNG (icon-data), um nome do tema, um FIFO e um PNG grande demais
  mute     registra e para de responder (SIGSTOP)
  watcher  um watcher alheio, já no ar antes da barra
Cada um se registra de novo quando o watcher muda de dono."""
import os
import signal
import sys
import threading

from gi.repository import Gio, GLib

WATCHER = "org.kde.StatusNotifierWatcher"
ITEM = "org.kde.StatusNotifierItem"
mode = sys.argv[1]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
loop = GLib.MainLoop()


def say(*text):
    print(mode, *text, flush=True)


raced = []


def mend():
    with open("/tmp/race.svg", "w") as out:
        out.write('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>')
    emit(path, ITEM, "NewIcon")
    return False


def export(path, xml, methods, props=None):
    info = Gio.DBusNodeInfo.new_for_xml(f"<node>{xml}</node>").interfaces[0]

    def call(_c, sender, _p, _i, method, args, invocation):
        answer = lambda: invocation.return_value(methods(sender, method, args.unpack()))
        if method == "GetLayout":
            say("item GetLayout")
        if mode == "broken" and method == "GetLayout":
            say("broken GetLayout")
            invocation.return_dbus_error("org.example.Broken", "no layout")
            return
        if mode == "lagging" and method == "GetLayout":
            GLib.timeout_add(1000, lambda: answer() and False)
        elif mode == "slowact" and method == "Activate":
            say("item Activate")
            error = "org.freedesktop.DBus.Error.UnknownMethod"
            GLib.timeout_add(3500, lambda: invocation.return_dbus_error(error, "no Activate") and False)
        elif mode == "quickfail" and method == "Activate":
            say("item Activate")
            error = "org.freedesktop.DBus.Error.UnknownMethod"
            GLib.timeout_add(900, lambda: invocation.return_dbus_error(error, "no Activate") and False)
        elif mode == "held" and method == "GetLayout":
            # Responde quando o teste mandar
            def release():
                if not os.path.exists("/tmp/release"):
                    return True
                answer()
                return False
            GLib.timeout_add(20, release)
        elif mode == "slow" and method == "GetLayout":
            GLib.timeout_add(3000, lambda: answer() and False)
        else:
            answer()

    def get(_c, _s, _p, _i, name):
        if mode == "race" and name == "IconName" and not raced:
            raced.append(True)
            GLib.timeout_add(40, mend)
        return props[name]

    get = get if props is not None else None
    bus.register_object(path, info, call, get, None)


def emit(path, interface, name, args=None):
    bus.emit_signal(None, path, interface, name, args)


if mode == "watcher":
    # Um nome sem dono, que o D-Bus saberia ativar: perguntar por ele não pode subir o serviço
    items = ["org.example.Victim/StatusNotifierItem"]

    def watcher(sender, method, args):
        if method == "RegisterStatusNotifierItem":
            item = sender + args[0] if args[0].startswith("/") else args[0] + "/StatusNotifierItem"
            items.append(item)
            props["RegisteredStatusNotifierItems"] = GLib.Variant("as", items)
            emit("/StatusNotifierWatcher", WATCHER, "StatusNotifierItemRegistered", GLib.Variant("(s)", (item,)))
            say("registered", item)

    props = {"RegisteredStatusNotifierItems": GLib.Variant("as", items)}
    export("/StatusNotifierWatcher", f"""<interface name="{WATCHER}">
      <method name="RegisterStatusNotifierItem"><arg type="s" direction="in"/></method>
      <method name="RegisterStatusNotifierHost"><arg type="s" direction="in"/></method>
      <property name="RegisteredStatusNotifierItems" type="as" access="read"/></interface>""", watcher, props)
    Gio.bus_own_name_on_connection(bus, WATCHER, Gio.BusNameOwnerFlags.NONE, lambda *_: say("own"), None)
    loop.run()
    sys.exit()

path = "/StatusNotifierItem" if mode == "name" else f"/org/ayatana/NotificationItem/{mode}"
checked = [False]
color = [0]


def ring(side):
    """Um anel branco sobre o nada, em ARGB."""
    half = (side - 1) / 2
    far = lambda x, y: ((x - half) ** 2 + (y - half) ** 2) ** 0.5
    return b"".join(b"\xff\xff\xff\xff" if 0.5 * half < far(x, y) <= half else bytes(4)
                    for y in range(side) for x in range(side))


def pixmap():
    if mode == "white":
        return GLib.Variant("a(iiay)", [(22, 22, ring(22))])
    rgb = [(255, 0, 0), (0, 255, 0)][color[0]]
    sides = (22, 44) if mode == "big" else (22,)
    return GLib.Variant("a(iiay)", [(n, n, bytes((255, *rgb)) * (n * n)) for n in sides])


props = {
    "Id": GLib.Variant("s", mode),
    "Title": GLib.Variant("s", f"fake {mode}"),
    "Status": GLib.Variant("s", "Active"),
    "IconName": GLib.Variant("s", "utilities-terminal" if mode == "name" else ""),
    "IconPixmap": pixmap() if mode != "name" else GLib.Variant("a(iiay)", []),
    "ItemIsMenu": GLib.Variant("b", False),
    "Menu": GLib.Variant("o", "/Menu"),
}


if mode in ("themea", "themeb"):
    import gi

    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf

    folder = f"/tmp/{mode}"
    os.makedirs(folder, exist_ok=True)
    picture = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, 16, 16)
    picture.fill(0xFF0000FF if mode == "themea" else 0x00FF00FF)
    picture.savev(f"{folder}/fake-app.png", "png", [], [])
    props["IconThemePath"] = GLib.Variant("s", folder)
    props["IconName"] = GLib.Variant("s", "fake-app")
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
def svg(folder, name, body):
    os.makedirs(folder, exist_ok=True)
    with open(f"{folder}/{name}", "w") as out:
        out.write(f'<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">{body}</svg>')
    return f"{folder}/{name}"


if mode == "systheme":
    os.makedirs("/tmp/systheme", exist_ok=True)
    props["IconThemePath"] = GLib.Variant("s", "/tmp/systheme")
    props["IconName"] = GLib.Variant("s", "folder")
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
if mode == "symbolic":
    svg("/tmp/symbolic", "fake-red-symbolic.svg", '<rect width="16" height="16" fill="#ff0000"/>')
    props["IconThemePath"] = GLib.Variant("s", "/tmp/symbolic")
    props["IconName"] = GLib.Variant("s", "fake-red-symbolic")
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
if mode == "svg":
    stripes = "".join(f'<rect x="{x / 2}" width="0.5" height="16" fill="{("#ff0000", "#0000ff")[x % 2]}"/>' for x in range(32))
    props["IconName"] = GLib.Variant("s", svg("/tmp/svg", "stripes.svg", stripes))
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
if mode == "dotdot":
    os.makedirs("/tmp/dotdot/bin", exist_ok=True)
    svg("/tmp/dotdot/share/icons", "dot-app.svg", '<rect width="16" height="16" fill="#00ff00"/>')
    props["IconThemePath"] = GLib.Variant("s", "/tmp/dotdot/bin/..//share/icons/")
    props["IconName"] = GLib.Variant("s", "dot-app")
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
if mode == "fifo":
    os.path.exists("/tmp/icon.fifo") or os.mkfifo("/tmp/icon.fifo")
    props["IconName"] = GLib.Variant("s", "/tmp/icon.fifo")
if mode == "zero":
    props["IconName"] = GLib.Variant("s", "/dev/zero")
if mode == "newicon":
    svg("/tmp/newicon", "app-1.svg", '<rect width="16" height="16" fill="#0000ff"/>')
    props["IconThemePath"] = GLib.Variant("s", "/tmp/newicon")
    props["IconName"] = GLib.Variant("s", "app-1")
    props["IconPixmap"] = GLib.Variant("a(iiay)", [])
if mode == "race":
    # Um SVG grande e sem fim: leva um tempo para falhar
    with open("/tmp/race.svg", "w") as out:
        out.write('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">' + '<rect width="1" height="1"/>' * 70000)
    props["IconName"] = GLib.Variant("s", "/tmp/race.svg")
if mode == "nofile":
    props["IconName"] = GLib.Variant("s", "/nonexistent/icon.png")


def item(_sender, method, args):
    say("item", method)


def export_item():
    activate = '<method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>' \
        if mode in ("name", "slowact", "quickfail") else ""
    export(path, f"""<interface name="{ITEM}">{activate}
      <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
      <method name="Scroll"><arg type="i" direction="in"/><arg type="s" direction="in"/></method>
      <signal name="NewIcon"/><signal name="NewStatus"><arg type="s"/></signal>
      {"".join(f'<property name="{k}" type="{v.get_type_string()}" access="read"/>' for k, v in props.items())}
      </interface>""", item, props)


# O "late" exporta o objeto depois de registrado
if mode == "late":
    GLib.timeout_add(2500, lambda: export_item() and False)
else:
    export_item()


def node(ident, children=(), **entries):
    kinds = {"label": "s", "type": "s", "toggle_type": "s", "toggle_state": "i", "children_display": "s",
             "enabled": "b", "icon_name": "s", "icon_data": "ay"}
    values = {k.replace("_", "-"): GLib.Variant(kinds[k], v) for k, v in entries.items()}
    return (ident, values, [GLib.Variant("(ia{sv}av)", c) for c in children])


def png(color, side):
    import gi

    gi.require_version("GdkPixbuf", "2.0")
    from gi.repository import GdkPixbuf

    picture = GdkPixbuf.Pixbuf.new(GdkPixbuf.Colorspace.RGB, False, 8, side, side)
    picture.fill(color)
    return picture.save_to_bufferv("png", [], [])[1]


def layout():
    if mode == "icons":
        os.path.exists("/tmp/row.fifo") or os.mkfifo("/tmp/row.fifo")
        return node(0, [
            node(1, label="Data", icon_data=png(0xFF00FFFF, 16)),
            node(2, label="Named", icon_name="folder"),
            node(3, label="Pipe", icon_name="/tmp/row.fifo"),
            node(4, label="Huge", icon_data=png(0xFF00FFFF, 2000)),
            node(5, label="Plain"),
            node(6, label="Sandboxed", icon_name="/app/share/icons/gone.png", icon_data=png(0xFF00FFFF, 16)),
        ], children_display="submenu")
    return node(0, [
        node(1, label="_Open"),
        node(2, label="Mute", toggle_type="checkmark", toggle_state=int(checked[0])),
        node(3, [node(31, label="Inside")], label="More", children_display="submenu"),
        node(4, type="separator"),
        node(5, label="Greyed", enabled=False),
        node(6, label="Quit"),
        *([node(7, label="A very long menu entry " * 20)] if mode == "long" else []),
    ], children_display="submenu")


def menu(_sender, method, args):
    if method == "GetLayout":
        return GLib.Variant("(u(ia{sv}av))", (1, layout()))
    if method == "AboutToShow":
        return GLib.Variant("(b)", (False,))
    say("event", args[0], args[1])
    if args[0] == 2:
        checked[0] = not checked[0]
        emit("/Menu", "com.canonical.dbusmenu", "LayoutUpdated", GLib.Variant("(ui)", (2, 0)))
    if args[0] == 6:
        GLib.timeout_add(100, loop.quit)


export("/Menu", """<interface name="com.canonical.dbusmenu">
  <method name="GetLayout"><arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
    <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/></method>
  <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
  <method name="Event"><arg type="i" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="in"/>
    <arg type="u" direction="in"/></method></interface>""", menu)

service = path
if mode == "name":
    service = f"{ITEM}-{os.getpid()}-1"
    Gio.bus_own_name_on_connection(bus, service, Gio.BusNameOwnerFlags.NONE, None, None)


live = []


def rotate(n):
    if live:
        bus.unregister_object(live.pop())
    at = f"/rotate/{n}"
    info = Gio.DBusNodeInfo.new_for_xml(f"""<node><interface name="{ITEM}">
      <property name="IconPixmap" type="a(iiay)" access="read"/></interface></node>""").interfaces[0]
    live.append(bus.register_object(at, info, None, lambda *_: pixmap(), None))
    bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem",
             GLib.Variant("(s)", (at,)), None, Gio.DBusCallFlags.NONE, -1, None, None)
    if n < 11:
        GLib.timeout_add(400, lambda: rotate(n + 1) and False)


def register(*_):
    if mode == "many":
        info = Gio.DBusNodeInfo.new_for_xml(f"""<node><interface name="{ITEM}">
          <property name="IconPixmap" type="a(iiay)" access="read"/></interface></node>""").interfaces[0]
        for n in range(12):
            bus.register_object(f"/many/{n}", info, None, lambda *_: pixmap(), None)
            bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem",
                     GLib.Variant("(s)", (f"/many/{n}",)), None, Gio.DBusCallFlags.NONE, -1, None, None)
        say("registered twelve")
        return

    if mode == "rotate":
        rotate(0)
        return

    def done(source, result):
        try:
            source.call_finish(result)
            say("registered")
        except GLib.Error as error:
            say("register failed", error.message)
        if mode == "mute":
            os.kill(os.getpid(), signal.SIGSTOP)

    bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem",
             GLib.Variant("(s)", (service,)), None, Gio.DBusCallFlags.NONE, -1, None, done)


if mode == "unowned":
    service = "org.example.Victim"


def new_icon():
    if mode == "newicon":
        svg("/tmp/newicon", "app-2.svg", '<rect width="16" height="16" fill="#00ff00"/>')
        props["IconName"] = GLib.Variant("s", "app-2")
    color[0] ^= 1
    props["IconPixmap"] = pixmap()
    emit(path, ITEM, "NewIcon")
    return True


def animate():
    color[0] += 1
    props["IconPixmap"] = GLib.Variant("a(iiay)", [(22, 22, bytes((255, color[0] % 256, 0, 0)) * 484)])
    emit(path, ITEM, "NewIcon")
    return True


def rename():
    color[0] += 1
    props["IconName"] = GLib.Variant("s", ("folder", "utilities-terminal")[color[0] % 2])
    emit(path, ITEM, "NewIcon")
    return True


def flood():
    while True:
        emit(path, ITEM, "NewIcon")


if mode == "anim":
    GLib.timeout_add(100, animate)
if mode == "names":
    GLib.timeout_add(150, rename)
if mode == "flood":
    GLib.timeout_add(1500, lambda: threading.Thread(target=flood, daemon=True).start())
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, new_icon)
Gio.bus_watch_name_on_connection(bus, WATCHER, Gio.BusNameWatcherFlags.NONE, register, None)
loop.run()
