#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar (o host vê os processos dele).
# A bandeja (swaydesk-tray) num Sway headless, com um D-Bus privado, os itens do fake-tray.py, o ponteiro virtual e
# o wtype. Dentro do swaydesk-smoke:debian13, com o repositório em /repo, os binários em /bin e /out gravável:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) --group-add $(getent group render | cut -d: -f3) \
#     --device /dev/dri -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro -v .../swaydesk-tray:/bin/swaydesk-tray:ro \
#     -v .../swaydesk-vpointer:/bin/swaydesk-vpointer:ro -v /tmp/out:/out swaydesk-smoke:debian13 \
#     /repo/rust/scripts/headless-tray.sh
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 GDK_BACKEND=wayland
export NO_AT_BRIDGE=1 GTK_A11Y=none SWAYDESK_TRAY_DEBUG=1
fail=0
ok() { echo "ok      $1"; }
bad() { echo "FALHOU  $1"; fail=1; }
check() { local name=$1; shift; if wait_for "$@"; then ok "$name"; else bad "$name"; fi; }
has() { grep -q -- "$2" "$1"; }
count() { [ "$(grep -c -- "$2" "$1")" -ge "$3" ]; }

# Um serviço que o D-Bus sobe se alguém perguntar pelo nome sem proibir: a bandeja não pode subir
export XDG_DATA_HOME=$HOME/.local/share
mkdir -p $XDG_DATA_HOME/dbus-1/services
printf '[D-BUS Service]\nName=org.example.Victim\nExec=/bin/sh -c "echo started >> /tmp/victim"\n' > $XDG_DATA_HOME/dbus-1/services/org.example.Victim.service
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
printf 'output HEADLESS-1 resolution 1280x720\nbar b4 {\n  position bottom\n  mode invisible\n  tray_output none\n}\nbindsym Mod4+t exec python3 /tmp/other.py\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)

# A "janela em uso": grava o que digitam nela
cat > /tmp/typed.py <<'PY'
import gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk
Gtk.init()
window = Gtk.Window(title="in use")
entry = Gtk.Entry()
entry.connect("changed", lambda e: open("/tmp/typed", "w").write(e.get_text()))
window.set_child(entry)
window.present()
entry.grab_focus()
GLib.MainLoop().run()
PY
sed 's/"in use"/"other"/; s|/tmp/typed|/tmp/typed2|' /tmp/typed.py > /tmp/other.py
python3 /tmp/typed.py > /tmp/typed.log 2>&1 &
types() {  # types TEXTO: chega à janela em uso
  : > /tmp/typed; wtype -s 300 "$1"; sleep 0.3; grep -q -- "$1" /tmp/typed
}
# Um teclado que fica: sem ele, o assento perde o teclado cada vez que um wtype sai, e nenhuma janela é a ativa
wtype -k Shift_L -s 3600000 -k Shift_L & keyboard=$!
trap 'kill $keyboard 2>/dev/null' EXIT
check "the window in use has the keyboard" types aa

L=/out/tray.log; F=/out/items.log
: > $F
python3 /repo/rust/scripts/fake-tray.py watcher >> $F 2>&1 &
watcher_pid=$!
check "the other watcher is up" has $F "watcher own"
swaydesk-tray > $L 2>&1 &
tray=$!
check "the tray sees the other watcher" has $L "another one owns the name"
python3 /repo/rust/scripts/fake-tray.py name >> $F 2>&1 &
name_pid=$!
check "an item by name shows" has $L "item loaded: org.kde.StatusNotifierItem-$name_pid-1/StatusNotifierItem icon=name=utilities-terminal"
check "the other watcher's unowned name is listed" has $L "item does not answer: org.example.Victim"
[ ! -e /tmp/victim ] && ok "asking about it starts no service" || bad "the tray started a service for an item"
kill $watcher_pid
check "the tray takes the name over" has $L "watcher: own"
check "the item registers with ours" count $F "name registered" 2
python3 /repo/rust/scripts/fake-tray.py path >> $F 2>&1 &
path_pid=$!
check "an item by path shows its pixmap" has $L "NotificationItem/path icon=pixmap=22x22"
check "it is drawn" has $L "NotificationItem/path drawn: pixmap 22x22"
first=$(grep -o "NotificationItem/path drawn: pixmap 22x22:[0-9a-f]*" $L | tail -1)
kill -USR1 $path_pid
changed() { [ "$(grep -o "NotificationItem/path drawn: pixmap 22x22:[0-9a-f]*" $L | tail -1)" != "$first" ]; }
check "NewIcon redraws" changed

# Registro: name (x=1234), path (x=1262)
P() { swaydesk-vpointer --size 1280x720 "$@"; }
sleep 0.5
grim /out/1-icons.png
P move 1234 13 click
check "left click activates" has $F "name item Activate"
P move 1262 13 click
check "left click without Activate opens the menu" has $L "menu open: .*NotificationItem/path entries=6"
sleep 0.5
grim /out/2-menu.png
wtype -s 300 -k Escape
check "Esc closes the menu" has $L "menu closed: Esc"
check "the keyboard is back after Esc" types bb
P move 1262 13 click right
check "right click opens the menu" count $L "menu open:" 2
P move 200 400 click
check "a click outside closes it" has $L "menu closed: click outside"
check "the keyboard is back after the click" types cc
# Teclado dentro do menu: o foco começa na 1ª linha; um Tab leva à marcação (2ª), e Enter
P move 1262 13 click right
check "menu again" count $L "menu open:" 3
sleep 0.3; wtype -s 300 -k Tab -k Return
check "a checkmark entry is clicked" has $F "path event 2 clicked"
P move 1262 13 click right
check "menu after the toggle" count $L "menu open:" 4
sleep 0.3; wtype -s 300 -k Tab -k Tab -k Return
sleep 0.5
grim /out/3-submenu.png
# o foco fica em "More": um Tab leva à entrada do submenu
wtype -s 300 -k Tab -k Return
check "a submenu entry is clicked" has $F "path event 31 clicked"
# O mesmo ícone de novo só fecha
P move 1262 13 click right
check "menu open for the toggle" count $L "menu open:" 5
sleep 0.3; P move 1262 13 click right; sleep 1
[ "$(grep -c "menu open:" $L)" = 5 ] && ok "a second click on the icon only closes" || bad "a second click on the icon reopened the menu"
# Com o submenu aberto o menu continua dentro da tela
P move 1262 13 click right; check "menu for the width" count $L "menu open:" 6
sleep 0.3; wtype -s 300 -k Tab -k Tab -k Return; sleep 0.8
grim -g "1276,30 4x200" -t ppm /tmp/edge.ppm
# a margem direita de 4 px fica sem o fundo do menu (o $bg-menu, #2e2e33); a mesma conferência mais à esquerda o acha
menu_bg() { python3 -c 'd=open(__import__("sys").argv[1],"rb").read().split(b"\n",3)[3]; raise SystemExit(bytes((46,46,51)) not in [d[i:i+3] for i in range(0,len(d),3)])' "$1"; }
grim -g "1180,30 90x200" -t ppm /tmp/inside.ppm
menu_bg /tmp/inside.ppm && ok "the menu's background is where the menu is" || bad "the menu's background was not found on the menu"
! menu_bg /tmp/edge.ppm &&
  ok "the menu stays inside the screen with its submenu" || bad "the menu runs past the right edge"
wtype -s 300 -k Escape
P move 1262 13 click middle
check "middle click" has $F "path item SecondaryActivate"
P move 1262 13 scroll 1
check "scroll" has $F "path item Scroll"

# Um app lento: o menu que chega tarde não abre nem toma o teclado
python3 /repo/rust/scripts/fake-tray.py slow >> $F 2>&1 &
slow_pid=$!
check "the slow item shows" has $L "item loaded: .*NotificationItem/slow"
opened=$(grep -c "menu open:" $L)
P move 1262 13 click right
check "a menu that arrives late is dropped" has $L "menu too late: .*NotificationItem/slow"
[ "$(grep -c "menu open:" $L)" = $opened ] && types dd && ok "it takes no keyboard" || bad "the late menu opened"
kill $slow_pid; check "the slow item goes" has $L "item removed: .*NotificationItem/slow"

# Um menu que não vem: o pedido termina, e o clique seguinte no mesmo ícone pede de novo (não é tomado por um que fecha)
python3 /repo/rust/scripts/fake-tray.py broken >> $F 2>&1 &
broken_pid=$!
check "the broken item shows" has $L "item loaded: .*NotificationItem/broken"
P move 1262 13 click right
check "its menu fails" has $L "menu does not answer"
sleep 0.5; P move 1262 13 click right
check "the next click asks for it again" count $F "broken GetLayout" 2
kill $broken_pid; check "the broken item goes" has $L "item removed: .*NotificationItem/broken"

python3 /repo/rust/scripts/fake-tray.py mute >> $F 2>&1 &
mute_pid=$!
check "a mute item is left out after the deadline" has $L "item does not answer: .*NotificationItem/mute"
P move 1262 13 click right
check "the tray still works beside a mute item" count $L "menu open:" 7
kill $path_pid
check "the menu closes with its item" has $L "menu closed: item gone"
check "a dead item goes" has $L "item removed: .*NotificationItem/path"
kill -9 $mute_pid

# Um item que ainda não exportou o objeto quando se registra (um app lento no login): é perguntado de novo
mark=0
start() { mark=$(wc -l < $L); python3 /repo/rust/scripts/fake-tray.py $1 >> $F 2>&1 & item_pid=$!; }
fresh() { tail -n +$((mark + 1)) $L | grep -q -- "$1"; }  # só o que o registro ganhou desde o último start
stop_item() { kill $item_pid; check "the $1 item goes" fresh "item removed: .*NotificationItem/$1"; sleep 0.3; }
start late
check "an item whose first read fails shows later" has $L "item loaded: .*NotificationItem/late"
stop_item late
# O mesmo nome de ícone em dois IconThemePath: cada app com o seu
start themea; a_pid=$item_pid
check "the first app's own icon" has $L "NotificationItem/themea drawn: file /tmp/themea/fake-app.png"
start themeb
check "another app's icon of the same name is its own" has $L "NotificationItem/themeb drawn: file /tmp/themeb/fake-app.png"
kill $a_pid; stop_item themeb; sleep 0.3
start nofile
check "an icon path that can't be opened falls back to the pixmap" has $L "NotificationItem/nofile drawn: pixmap 22x22"
stop_item nofile
start big
check "the pixmap for the screen's scale" has $L "NotificationItem/big drawn: pixmap 22x22"
swaymsg -q output HEADLESS-1 scale 2
check "a screen at scale 2 gets the bigger pixmap" has $L "NotificationItem/big drawn: pixmap 44x44"
swaymsg -q output HEADLESS-1 scale 1; sleep 1
stop_item big
# IconThemePath com um ícone do tema do sistema: fica pelo nome, para seguir a troca de tema e a cor do texto
start systheme
check "a system icon stays a name, so a theme change redraws it" has $L "NotificationItem/systheme drawn: name folder"
stop_item systheme
# O último ícone é o mais à direita: o vermelho puro dele (ou não) na tela
red_in() { grim -g "$1" -t ppm /tmp/red.ppm; python3 -c 'd=open("/tmp/red.ppm","rb").read().split(b"\n",3)[3]; raise SystemExit(bytes((255,0,0)) not in [d[i:i+3] for i in range(0,len(d),3)])'; }
start themea
check "a red icon" fresh "NotificationItem/themea drawn"
sleep 0.5; red_in "1254,5 16x16" && ok "the red probe sees a red icon" || bad "the red probe doesn't see a red icon"
stop_item themea
start symbolic
check "a symbolic icon of the item's own" has $L "NotificationItem/symbolic drawn: file /tmp/symbolic/fake-red-symbolic.svg"
sleep 0.5; ! red_in "1254,5 16x16" && ok "it takes the text color of the bar" || bad "the symbolic icon kept its own red"
stop_item symbolic
swaymsg -q output HEADLESS-1 scale 2; sleep 1
start svg
check "an SVG by path" has $L "NotificationItem/svg drawn: file /tmp/svg/stripes.svg"
sleep 0.5; red_in "600,0 40x26" && ok "it is sharp at scale 2" || bad "the SVG is blurry at scale 2"
stop_item svg
swaymsg -q output HEADLESS-1 scale 1; sleep 1
# O IconThemePath como o app o escreve, sem arrumar: o ícone da pasta dele é achado do mesmo jeito
start dotdot
check "an IconThemePath that isn't tidy still gives its icon" has $L "NotificationItem/dotdot drawn: file /tmp/dotdot/share/icons/dot-app.svg"
stop_item dotdot
start long
check "the long menu's item" has $L "item loaded: .*NotificationItem/long"
P move 1262 13 click right
check "its menu" has $L "menu open: .*NotificationItem/long"
sleep 0.5
check "the separator has a height" has $L "separator height: [1-9]"
grim -g "20,30 300x300" -t ppm /tmp/wide.ppm
! menu_bg /tmp/wide.ppm && ok "a long label doesn't stretch the menu across the screen" || bad "the long label stretched the menu"
wtype -s 300 -k Escape
# Um painel que reserva espaço embaixo (a dock em "always"): o clique nele fecha o menu
swaymsg -q bar b4 mode dock; sleep 1
closed=$(grep -c "menu closed: click outside" $L)
P move 1262 13 click right
check "menu over the panel" count $L "menu open: .*NotificationItem/long" 2
P move 200 712 click
check "a click on a panel that reserves space closes the menu" count $L "menu closed: click outside" $((closed + 1))
wtype -s 300 -k Escape
swaymsg -q bar b4 mode invisible; sleep 0.5
stop_item long

# Arquivos hostis como ícone: a bandeja segue respondendo, com o pixmap que veio
answers() { timeout 3 busctl --user get-property org.kde.StatusNotifierWatcher /StatusNotifierWatcher org.kde.StatusNotifierWatcher ProtocolVersion >/dev/null 2>&1; }
rss() { awk '/^VmRSS/{print int($2 / 1024)}' /proc/$tray/status; }
for hostile in fifo zero; do
  start $hostile
  check "$hostile as the icon: the pixmap instead" has $L "NotificationItem/$hostile drawn: pixmap"
  answers && ok "$hostile as the icon: the tray answers" || bad "$hostile as the icon: the tray hangs"
  [ "$(rss)" -lt 250 ] && ok "$hostile as the icon: $(rss) MB" || bad "$hostile as the icon: $(rss) MB"
  if answers; then stop_item $hostile; else
    kill $item_pid; kill -9 $tray; wait $tray 2>/dev/null; sleep 0.5; swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2
  fi
done
start newicon
check "the first icon of a folder" has $L "NotificationItem/newicon drawn: file /tmp/newicon/app-1.svg"
sleep 0.5; kill -USR1 $item_pid
check "an icon written just before NewIcon is found" has $L "NotificationItem/newicon drawn: file /tmp/newicon/app-2.svg"
stop_item newicon
start unowned
check "a registration of an unowned name is refused" has $L "watcher: registration refused: \"org.example.Victim\""
[ ! -e /tmp/victim ] && ok "it starts no service" || bad "a registration started a service"
kill $item_pid
start anim
check "an animated item shows" has $L "NotificationItem/anim drawn"
sleep 3; lines=$(grep -c "item loaded: .*NotificationItem/anim" $L)
[ $lines -le 2 ] && ok "an animated icon logs no line per frame" || bad "an animated icon logged $lines lines"
stop_item anim
start names
check "an item that changes its icon's name shows" fresh "NotificationItem/names drawn: name"
sleep 3; lines=$(tail -n +$((mark + 1)) $L | grep -c "item loaded: .*NotificationItem/names")
[ $lines -le 2 ] && ok "a name per frame logs no line per frame" || bad "names logged $lines lines"
stop_item names
ticks_of() { awk '{print $14 + $15}' /proc/$tray/stat; }
start flood
check "a flooding item shows" has $L "NotificationItem/flood drawn"
sleep 2.5; before=$(ticks_of); sleep 4; used=$(($(ticks_of) - before))
[ $used -le 100 ] && ok "a flood of signals: $used ticks in 4 s" || bad "a flood of signals: $used ticks in 4 s"
stop_item flood

# Um atalho com o menu aberto: o teclado vai com quem o usuário foi
menu_left() { count $L "menu closed: sway " $1; }
start long
P move 1262 13 click right
check "a menu before the shortcut" fresh "menu open: .*NotificationItem/long"
sleep 0.5; rm -f /tmp/typed2; wtype -s 300 -M logo -k t -m logo; sleep 3
check "a new window closes the menu" menu_left 1
wtype -s 300 hello; sleep 0.5
[ "$(cat /tmp/typed2 2>/dev/null)" = hello ] && ok "the new window has the keyboard" || bad "the new window got '$(cat /tmp/typed2 2>/dev/null)'"
! grep -q "long event" $F && ok "nothing was chosen in the menu" || bad "typing chose a menu entry"
pkill -u "$(id -u)" -f /tmp/other.py; sleep 0.5
P move 1262 13 click right; sleep 0.8
swaymsg -q workspace 2
check "a workspace change closes the menu" menu_left 2
swaymsg -q workspace 1; sleep 0.5
stop_item long

# O Activate que demora e falha: o menu não abre segundos depois do clique
start slowact
check "the slow activation item shows" has $L "item loaded: .*NotificationItem/slowact"
opened=$(grep -c "menu open:" $L)
P move 1262 13 click; sleep 4.5
check "a menu after a slow Activate is dropped" has $L "menu too late: .*NotificationItem/slowact"
[ "$(grep -c "menu open:" $L)" = $opened ] && types ee && ok "no keyboard is taken" || bad "the menu opened after a slow Activate"
stop_item slowact

# Um monitor que sai com o menu aberto, e todos de uma vez; depois, um menu novo
swaymsg -q create_output; swaymsg -q "output HEADLESS-1 position 0 0, output HEADLESS-2 resolution 1280x720 position 1280 0"; sleep 1
start long
check "the long item shows with two monitors" fresh "item loaded: .*NotificationItem/long"
opened() { count $L "menu open: .*NotificationItem/long" $1; }
base=$(grep -c "menu open: .*NotificationItem/long" $L)
Q() { swaydesk-vpointer --size 2560x720 "$@"; }
Q move 1262 13 click right
check "a menu with two monitors" opened $((base + 1))
sleep 0.5; swaymsg -q output HEADLESS-2 disable
check "the other monitor leaving closes it" has $L "menu closed: monitors changed"
swaymsg -q output HEADLESS-2 enable; sleep 1
Q move 1262 13 click right
check "a new menu after it" opened $((base + 2))
sleep 0.5; swaymsg -q 'output * disable'; sleep 1; swaymsg -q 'output * enable'; sleep 2
swaymsg -q output HEADLESS-1 position 0 0, output HEADLESS-2 position 1280 0; sleep 1
kill -0 $tray 2>/dev/null && ok "alive after every monitor left with a menu open" || bad "the tray died"
# O foco pode ter ido para o outro monitor; um menu que ainda segurasse o teclado o manteria mesmo assim
swaymsg -q '[title="in use"] focus'; sleep 0.5
types ff && ok "the keyboard is back" || bad "the keyboard is stuck after the monitors left"
swaymsg -q focus output HEADLESS-1
Q move 1262 13 click right
check "a new menu after all of them left" opened $((base + 3))
sleep 0.5; wtype -s 300 -k Escape
stop_item long
swaymsg -q output HEADLESS-2 disable; sleep 1

# Um programa que registra itens sem parar não toma a bandeja
start many
check "a program's items show" has $L "item added: .*/many/0\$"
check "the newest item gets in" has $L "item loaded: .*/many/11 "
sleep 1; live=$(($(grep -c "item added: .*/many/" $L) - $(grep -c "item removed: .*/many/" $L)))
[ $live = 8 ] && ok "one program keeps 8 items" || bad "one program kept $live items"
kill $item_pid; sleep 1

# Um NewIcon enquanto o ícone anterior é lido
start race
check "an icon mended while it was being read is drawn" has $L "NotificationItem/race drawn: file /tmp/race.svg"
stop_item race

# Um ícone animado não relê os dos outros
start themea; still_pid=$item_pid
check "a still icon" fresh "NotificationItem/themea drawn: file"
start anim; sleep 1; before=$(grep -c "themea drawn" $L); sleep 2; after=$(grep -c "themea drawn" $L)
[ $before = $after ] && ok "an animated icon redraws only itself" || bad "the other icon was redrawn $((after - before)) times"
stop_item anim; kill $still_pid; sleep 0.5

# Um atalho antes de o menu chegar: ele não abre por cima da janela nova
start lagging
check "the lagging item shows" has $L "item loaded: .*NotificationItem/lagging"
opened=$(grep -c "menu open:" $L); rm -f /tmp/typed2
P move 1262 13 click right; wtype -M logo -k t -m logo; sleep 3
[ "$(grep -c "menu open:" $L)" = $opened ] && ok "a shortcut drops the menu still on its way" || bad "the menu opened over the new window"
wtype -s 300 world; sleep 0.5
[ "$(cat /tmp/typed2 2>/dev/null)" = world ] && ok "the window from the shortcut keeps the keyboard" || bad "the new window got '$(cat /tmp/typed2 2>/dev/null)'"
wtype -s 300 -k Escape; pkill -u "$(id -u)" -f /tmp/other.py; sleep 0.5
stop_item lagging

# A barra que sai com o menu aberto não deixa o swaymsg dos eventos para trás
start long
check "the long item shows before the tray exits" fresh "item loaded: .*NotificationItem/long"
P move 1262 13 click right
check "a menu open when the tray exits" fresh "menu open: .*NotificationItem/long"
sleep 0.5
subscriptions() { pgrep -u "$(id -u)" -f 'swaymsg -t subscribe -m .*window'; }
[ -n "$(subscriptions)" ] && ok "the menu listens to Sway" || bad "no subscription found"
kill $tray; wait $tray 2>/dev/null
orphans_gone() { [ -z "$(subscriptions)" ]; }
check "no swaymsg is left behind" orphans_gone
swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2
kill $item_pid; sleep 0.5

# Um ícone religado com caminho novo (AppIndicator): os caminhos mortos não contam no limite do programa
start rotate
check "the twelfth path of a re-enabled icon shows" has $L "item loaded: .*/rotate/11 "
kill $item_pid; sleep 1

# Quem fica com o teclado: tudo o que pode acontecer com um menu pedido (ainda não chegou) ou aberto.
#
#   o que acontece            menu pedido                      menu aberto
#   outra camada com teclado  (abre por cima: o clique é de    fecha; fica com a camada, e depois
#                              há pouco, e o Sway não avisa)     dela com a janela em uso
#   janela nova               não abre; a janela nova          fecha; a janela nova
#   foco em outra janela      não abre; a outra                fecha; a outra
#   outro workspace           não abre                         fecha
#   monitor que sai           (o da barra: sem ícone, não      fecha; a janela em uso (acima)
#                              abre)
#   segundo clique no ícone   não abre; depois do prazo,       fecha; a janela em uso
#                              pede de novo
#   Activate lento que falha  janela nova no meio: não abre    -
#   menu lento demais         não abre; a janela em uso        -
#   tela de bloqueio          não abre; nenhuma tecla chega    fecha; nenhuma tecla chega; ao
#                             destravar, a janela em uso        destravar, a janela em uso
#   o app morre               não abre; a janela em uso        fecha; a janela em uso
cat > /tmp/layer.py <<'PY'
import signal, sys
import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import GLib, Gtk, Gtk4LayerShell as Shell
Gtk.init()
window = Gtk.Window()
Shell.init_for_window(window)
Shell.set_layer(window, Shell.Layer.OVERLAY)
Shell.set_keyboard_mode(window, Shell.KeyboardMode.EXCLUSIVE)
entry = Gtk.Entry()
entry.connect("changed", lambda e: open("/tmp/typed3", "w").write(e.get_text()))
window.set_child(entry)
window.connect("notify::is-active", lambda w, _: w.is_active() and open("/tmp/layer.active", "w").close())


def show():
    window.present()
    entry.grab_focus()
    return True


def blinks():
    # Duas saídas curtas, com o intervalo menor que a carência do menu
    for at, shown in ((1, True), (60, False), (130, True), (190, False)):
        GLib.timeout_add(at, lambda shown=shown: (show() if shown else window.set_visible(False)) and False)
    return True


if "hidden" in sys.argv:
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, show)
    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR2, blinks)
    open("/tmp/layer.ready", "w").close()
else:
    show()
GLib.MainLoop().run()
PY
layer_start() {  # layer_start [hidden]
  rm -f /tmp/layer.ready /tmp/layer.active
  LD_PRELOAD=libgtk4-layer-shell.so.0 python3 /tmp/layer.py ${1:-} > /tmp/layer.log 2>&1 & layer=$!
}
layer_up() { layer_start; wait_for test -e /tmp/layer.active; sleep 0.3; }
who() {  # quem recebe o que se digita agora: use, other, layer ou none (o menu, ou ninguém)
  rm -f /tmp/typed /tmp/typed2 /tmp/typed3; wtype -s 300 qq; sleep 0.4
  if grep -qs qq /tmp/typed3; then echo layer; elif grep -qs qq /tmp/typed2; then echo other; elif grep -qs qq /tmp/typed; then echo use; else echo none; fi
}
opens() { grep -c "menu open:" $L; }
row() {  # row NOME QUEM ABERTURAS_ANTES ABERTURAS_A_MAIS
  local got n; got=$(who); n=$(($(opens) - $3))
  [ "$(requests)" -gt $asked ] || bad "$1: the click asked the item nothing"  # sem item, a linha passaria à toa
  [ "$got" = "$2" ] && [ $n = $4 ] && ok "$1: keyboard with $2" || bad "$1: keyboard with $got (expected $2), $n menus opened (expected $4)"
}
requests() { grep -c " item \(GetLayout\|Activate\)" $F; }
# um item só dele, carregado e pronto para o clique
ask() { start $1; check "the $1 item is loaded" fresh "item loaded: .*NotificationItem/$1"; sleep 0.5; opened=$(opens); asked=$(requests); }
new_window() { wtype -M logo -k t -m logo; }
close_other() { pkill -u "$(id -u)" -f /tmp/other.py; sleep 0.5; }
gone() { kill $item_pid 2>/dev/null; wtype -s 300 -k Escape; sleep 0.8; swaymsg -q '[title="in use"] focus'; sleep 0.3; }
click_item() { P move 1262 13 click ${1:-right}; }

ask lagging; click_item; new_window; sleep 2.5; row "asked, a new window" other $opened 0; close_other; gone
python3 /tmp/other.py > /tmp/other.log 2>&1 & sleep 1.5; swaymsg -q '[title="in use"] focus'; sleep 0.3
ask lagging; click_item; sleep 0.2; swaymsg -q '[title="other"] focus'; sleep 2.5; row "asked, focus on another window" other $opened 0; close_other; gone
ask lagging; click_item; sleep 0.2; swaymsg -q workspace 2; sleep 2.5; row "asked, another workspace" none $opened 0; swaymsg -q workspace 1; gone
ask lagging; click_item; sleep 0.2; click_item; sleep 2.5; row "asked, a second click" use $opened 0; gone
ask lagging; click_item; sleep 0.2; kill $item_pid; sleep 2.5; row "asked, the app dies" use $opened 0; gone
ask quickfail; click_item left; sleep 0.2; new_window; sleep 2.5; row "a slow Activate that fails, a new window meanwhile" other $opened 0; close_other; gone
ask slow; late=$(grep -c "menu too late" $L); click_item; sleep 2; click_item; sleep 5; row "a menu too slow, asked again after the deadline" use $opened 0
[ $(($(grep -c "menu too late" $L) - late)) = 1 ] && ok "the second click asks again" || bad "the second click was taken as closing"; gone

layer_start hidden; wait_for test -e /tmp/layer.ready; rm -f /tmp/release
ask held; click_item; sleep 0.2; kill -USR1 $layer; wait_for test -e /tmp/layer.active; touch /tmp/release; sleep 1.2
row "asked, another layer (the menu still opens over it)" none $opened 1
wtype -s 300 -k Escape; sleep 0.8; row "after Esc, that layer has it back" layer $opened 1; kill $layer; gone
layer_start hidden; wait_for test -e /tmp/layer.ready
ask long; click_item; sleep 1.2; kill -USR2 $layer; sleep 1.5; row "open, two short blinks of another layer" none $opened 1; kill $layer; gone
ask long; click_item; sleep 1; layer_up; sleep 1; row "open, another layer takes the keyboard" layer $opened 1
kill $layer; sleep 1; row "open, after that layer leaves" use $opened 1; gone
# A tela de bloqueio (o swaylock, que sai destravando com SIGUSR1): nenhuma tecla chega ao menu enquanto está
# bloqueada, e ao destravar ele não está à espera com o teclado
# Um teclado novo antes de cada bloqueio: com o de antes, o segundo swaylock cai ("Unknown keymap format 0")
new_keyboard() { kill $keyboard; wait $keyboard 2>/dev/null; wtype -k Shift_L -s 3600000 -k Shift_L & keyboard=$!; sleep 0.5; }
lock() { new_keyboard; swaylock -e -c 000000 > /tmp/swaylock.log 2>&1 & locker=$!; sleep 1; kill -0 $locker 2>/dev/null || bad "the lock screen didn't start: $(cat /tmp/swaylock.log)"; }
events() { grep -c " event " $F; }
keys_under_lock() {  # Enter e Tab digitados na tela de bloqueio não escolhem nada no menu
  local before; before=$(events); wtype -s 300 -k Return -k Tab -k space; sleep 0.8
  [ $(events) = $before ] && ok "$1: no key reaches the menu" || bad "$1: the menu got a key under the lock"
}
unlock() { kill -0 $locker 2>/dev/null || bad "the lock screen died: $(cat /tmp/swaylock.log)"; kill -USR1 $locker; wait $locker 2>/dev/null; sleep 1.2; }
ask lagging; click_item; sleep 0.2; lock; sleep 1.5; keys_under_lock "asked, then the lock"; unlock; row "asked, after unlocking (it never opens)" use $opened 0; gone
ask long; click_item; sleep 1; shut=$(grep -c "menu closed: " $L); lock; keys_under_lock "open, then the lock"
[ $(grep -c "menu closed: " $L) = $((shut + 1)) ] && ok "open, then the lock: the menu closes" || bad "the menu stayed open under the lock"
unlock; row "open, after unlocking" use $opened 1; gone

ask long; click_item; sleep 1; new_window; sleep 1.5; row "open, a new window" other $opened 1; close_other; gone
python3 /tmp/other.py > /tmp/other.log 2>&1 & sleep 1.5; swaymsg -q '[title="in use"] focus'; sleep 0.3
ask long; click_item; sleep 1; swaymsg -q '[title="other"] focus'; sleep 1.5; row "open, focus on another window" other $opened 1; close_other; gone
ask long; click_item; sleep 1; swaymsg -q workspace 2; sleep 1.5; row "open, another workspace" none $opened 1; swaymsg -q workspace 1; gone
ask long; click_item; sleep 1; click_item; sleep 1.5; row "open, a second click" use $opened 1; gone
ask long; click_item; sleep 1; kill $item_pid; sleep 1.5; row "open, the app dies" use $opened 1; gone
ask long; click_item; sleep 1.5; row "open and left alone" none $opened 1; gone

# Uma janela que já existe é focada logo depois do clique, antes de a assinatura estar de pé (um swaymsg lento)
mkdir -p /tmp/slowbin
printf '#!/bin/sh\ncase "$*" in *subscribe*window*) sleep 0.7 ;; esac\nexec %s "$@"\n' "$(command -v swaymsg)" > /tmp/slowbin/swaymsg
chmod +x /tmp/slowbin/swaymsg
kill $tray; wait $tray 2>/dev/null
PATH=/tmp/slowbin:$PATH swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2
python3 /tmp/other.py > /tmp/other.log 2>&1 & sleep 1.5
swaymsg -q '[title="in use"] focus'; sleep 0.5
start lagging
check "the lagging item shows again" fresh "item loaded: .*NotificationItem/lagging"
opened=$(grep -c "menu open:" $L)
P move 1262 13 click right; sleep 0.2; swaymsg -q '[title="other"] focus'; sleep 3
[ "$(grep -c "menu open:" $L)" = $opened ] && ok "focusing another window right after the click drops the menu" || bad "the menu opened over the window just focused"
wtype -s 300 -k Escape; pkill -u "$(id -u)" -f /tmp/other.py
kill $item_pid; sleep 0.5
kill $tray; wait $tray 2>/dev/null
swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2
# O primeiro menu de uma bandeja que acabou de subir começa na primeira linha, como os seguintes
start long
check "the item for the first menu" fresh "item loaded: .*NotificationItem/long"
P move 1262 13 click right
check "the first menu of a new tray" fresh "menu open: .*NotificationItem/long"
sleep 0.5; wtype -s 300 -k Return
check "Enter on it picks the first entry" has $F "long event 1 clicked"
stop_item long
# Ícones nas linhas do menu, com as regras dos ícones da barra
start icons
check "the item with row icons shows" has $L "item loaded: .*NotificationItem/icons"
P move 1262 13 click right
check "its menu" has $L "menu open: .*NotificationItem/icons"
check "a PNG row icon is drawn" has $L "NotificationItem/icons row 1 drawn: data"
check "a named row icon is drawn" has $L "NotificationItem/icons row 2 drawn: name folder"
check "a row icon path that can't be opened falls back to the picture" has $L "NotificationItem/icons row 6 drawn: data"
sleep 0.5; grim -g "900,30 380x250" -t ppm /tmp/rows.ppm
python3 -c 'd=open("/tmp/rows.ppm","rb").read().split(b"\n",3)[3]; raise SystemExit(bytes((255,0,255)) not in [d[i:i+3] for i in range(0,len(d),3)])' &&
  ok "the row icon is on the screen" || bad "the row icon is not on the screen"
answers && ok "a FIFO as a row icon: the tray answers" || bad "a FIFO as a row icon hangs the tray"
! grep -q "row 3 drawn\|row 4 drawn" $L && ok "a pipe and a huge picture are left out" || bad "a bad row icon was drawn"
wtype -s 300 -k Escape
stop_item icons

# Na área vazia, um menu que responde na hora, e a assinatura de pé só com o menu já na tela: ele fica
kill $tray; wait $tray 2>/dev/null
PATH=/tmp/slowbin:$PATH swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2
swaymsg -q workspace 3; sleep 0.5
start long
check "the long item shows in the empty area" fresh "item loaded: .*NotificationItem/long"
closed=$(grep -c "menu closed: sway" $L)
P move 1262 13 click right; sleep 2.5
[ "$(grep -c "menu closed: sway" $L)" = $closed ] && ok "a menu over an empty workspace stays open" || bad "the menu closed by itself"
wtype -s 300 -k Escape; kill $item_pid; sleep 0.5
swaymsg -q workspace 1
kill $tray; wait $tray 2>/dev/null
swaydesk-tray >> $L 2>&1 & tray=$!; sleep 2

# Reiniciar a bandeja: os ícones voltam sem reiniciar o app
kill $tray; wait $tray 2>/dev/null
swaydesk-tray > /out/tray-2.log 2>&1 &
tray=$!
check "the icons come back after a restart" has /out/tray-2.log "item loaded: org.kde.StatusNotifierItem-$name_pid-1"

# 5 rodadas de 40 desligamentos, com dois monitores e, a cada rodada, um desligamento de todos
swaymsg -q output HEADLESS-2 enable
L=/out/tray-2.log
check "a strip on each monitor" has $L "strips: 2"
for round in 1 2 3 4 5; do
  for n in $(seq 40); do
    out=HEADLESS-$((n % 2 + 1))
    swaymsg -q output $out disable; sleep 0.05; swaymsg -q output $out enable; sleep 0.05
  done
  swaymsg -q 'output * disable'; sleep 0.3; swaymsg -q 'output * enable'; sleep 1
  kill -0 $tray 2>/dev/null && [ "$(grep 'strips:' $L | tail -1)" = "swaydesk-tray: strips: 2" ] &&
    ! grep -q "item removed" $L && ok "round $round: 40 drops, alive, 2 strips, no icon lost" ||
    bad "round $round"
done
# só o item "name" sobrou, no canto; um monitor só, em 0,0, para o ponteiro
swaymsg -q output HEADLESS-2 disable; swaymsg -q output HEADLESS-1 position 0 0; sleep 1
P move 1262 13 click
check "clicks still reach the item" count $F "name item Activate" 2
grim -o HEADLESS-1 /out/4-after-drops.png
# Abrir e fechar menus, e perder monitores, não pode fazer o processo crescer (no GTK 4.18 do Debian 13, destruir
# uma janela deixa os buffers dela para trás)
pss() { awk '/^Pss:/{print int($2 / 1024)}' /proc/$tray/smaps_rollup; }
cycle() {  # cycle N: abre e fecha o menu N vezes
  local i
  for i in $(seq $1); do P move 1262 13 click right; sleep 0.15; P move 200 400 click; sleep 0.1; done
}
cycle 3; sleep 1; before=$(pss); opened=$(grep -c "menu open:" $L)
cycle 30; sleep 1; after=$(pss)
[ $(($(grep -c "menu open:" $L) - opened)) -ge 25 ] && [ $((after - before)) -le 6 ] &&
  ok "30 menus: PSS $before -> $after MB" || bad "30 menus: PSS $before -> $after MB, $(($(grep -c "menu open:" $L) - opened)) opened"
swaymsg -q output HEADLESS-2 enable; sleep 1
drops() { local n; for n in $(seq $1); do swaymsg -q output HEADLESS-2 disable; sleep 0.05; swaymsg -q output HEADLESS-2 enable; sleep 0.05; done; sleep 2; }
drops 5; before=$(pss); drops 40; after=$(pss)
[ $((after - before)) -le 4 ] && ok "40 drops: PSS $before -> $after MB" || bad "40 drops: PSS $before -> $after MB"
swaymsg -q output HEADLESS-2 disable; sleep 1

# Em repouso: a CPU do processo em 10 s (em tiques de 1/100 s)
ticks_of() { awk '{print $14 + $15}' /proc/$tray/stat; }
sleep 2; before=$(ticks_of); sleep 10; used=$(($(ticks_of) - before))
[ $used -le 1 ] && ok "idle CPU: $used ticks in 10 s" || bad "idle CPU: $used ticks in 10 s"
! grep -E "CRITICAL|panicked|Gtk-WARNING|GLib-GIO-WARNING" /out/tray.log /out/tray-2.log && ok "no warnings" || bad "warnings in the log"
kill $tray
exit $fail
