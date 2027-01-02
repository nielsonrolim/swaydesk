#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar (o host vê os processos dele).
# O lançador (Alt+Espaço e Super+`, o rofi 1.7 do Debian 13, pelo Xwayland) aberto por cima de um menu da bandeja, de
# um popup, do menu da dock e da grade de apps, num Sway headless: o teclado tem de ficar com ele, o Esc fecha, e o
# que se digita depois chega à janela em uso. Dentro do swaydesk-smoke:debian13-rofi, com o repositório em /repo, os
# binários em /bin e /out gravável:
#
#   docker run --rm --memory 4g --memory-swap 4g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     -v .../swaydesk-tray:/bin/swaydesk-tray:ro (e o swaydesk-audio-popup, o swaydesk-calendar,
#     o swaydesk-drawer, o swaydesk-dock, o swaydesk-session-menu, o swaydesk-click-catcher e o swaydesk-vpointer) -v /tmp/out:/out swaydesk-smoke:debian13-rofi /repo/rust/scripts/headless-launcher.sh
set -u
for f in tray audio-popup calendar drawer dock session-menu click-catcher vpointer; do
  [ -x /bin/swaydesk-$f ] || { echo "FALHOU  falta o /bin/swaydesk-$f"; exit 1; }
done
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/share/applications" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 GDK_BACKEND=wayland
export NO_AT_BRIDGE=1 GTK_A11Y=none PATH=/tmp/bin:$PATH
mkdir -p /tmp/bin; for f in /repo/home/.local/bin/*; do ln -s "$f" /tmp/bin/; done
printf '[Desktop Entry]\nType=Application\nName=Zebra\nExec=touch /tmp/zebra\n' > "$HOME/.local/share/applications/zebra.desktop"
fail=0
ok() { echo "ok      $1"; }
bad() { echo "FALHOU  $1"; fail=1; }
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
printf 'output HEADLESS-1 resolution 1280x720\nbindsym Alt+space exec sway-launcher toggle\nbindsym Mod4+t exec sway-launcher windows\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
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
printf 'import gi\ngi.require_version("Gtk", "4.0")\nfrom gi.repository import GLib, Gtk\nGtk.init()\nw = Gtk.Window(title="other")\nw.set_child(Gtk.Label(label="other"))\nw.present()\nGLib.MainLoop().run()\n' > /tmp/other.py
python3 /tmp/typed.py > /tmp/typed.log 2>&1 &
new_keyboard() { [ -z "${keeper:-}" ] || { kill $keeper; wait $keeper 2>/dev/null; }; wtype -s 3600000 -k F24 & keeper=$!; }
new_keyboard
swaydesk-vpointer sleep 3600000 & pointer_keeper=$!
trap 'kill $keeper $pointer_keeper 2>/dev/null' EXIT
me=$(id -u)
# O rofi do Wayland (o 2, no Arch e no Ubuntu) toma o teclado sozinho: a grade segue aberta por baixo, e o menu da sessão
# não o impede de abrir
case $(rofi -version) in *"Version: 1."*) wayland= ;; *) wayland=1 ;; esac
types() { : > /tmp/typed; wtype -s 200 "$1"; sleep 0.3; grep -q -- "$1" /tmp/typed; }
rofi_up() { pgrep -u "$me" -x rofi > /dev/null; }
rofi_gone() { ! rofi_up; }
press() { wtype -M alt -k space -m alt; }
P() { swaydesk-vpointer --size 1280x720 "$@"; }
wait_for types aa && ok "a janela em uso tem o teclado" || bad "a janela em uso não tem o teclado"

swaydesk-tray > /out/tray.log 2>&1 &
sleep 1; python3 /repo/rust/scripts/fake-tray.py long > /out/items.log 2>&1 &
start_drawer() { swaydesk-drawer start > /out/drawer.log 2>&1 & }
start_drawer
mkdir -p "$HOME/.local/share/sway-dock"; echo zebra > "$HOME/.local/share/sway-dock/pinned"
swaydesk-dock > /out/dock.log 2>&1 &
sleep 3
surface() {  # abre a superfície por baixo
  case $1 in
    none) ;;
    tray) n=$(grep -c "menu open:" /out/tray.log); P move 1262 13 click right
      for _ in $(seq $ticks); do [ "$(grep -c "menu open:" /out/tray.log)" -gt "$n" ] && break; sleep 0.1; done ;;
    audio) swaydesk-audio-popup > /out/audio.log 2>&1 & ;;
    calendar) swaydesk-calendar > /out/calendar.log 2>&1 & ;;
    drawer) swaydesk-drawer ;;
    dock) P move 640 719; sleep 1; read -r dx dy _ dh < $XDG_RUNTIME_DIR/sway-dock.area; P move $((dx + 30)) $((dy + dh / 2)) click right ;;
    grid-menu) P move 335 190; swaydesk-drawer; sleep 1.2; wtype zebra; sleep 0.8; P move 336 190 sleep 100 click right ;;  # o menu de um app
    session) swaydesk-session-menu > /out/session.log 2>&1 & ;;
  esac
  [ "$1" = none ] || sleep 1.5
}
clean() {
  pkill -u "$me" -x rofi; pkill -u "$me" -f 'swaydesk-(audio-popup|calendar|session-menu)'
  [ ! -e $XDG_RUNTIME_DIR/sway-drawer.shown ] || swaydesk-drawer
  sleep 0.6; P move 640 500; wtype -k Escape; sleep 0.4; swaymsg -q '[title="in use"] focus'; sleep 0.3
}
# Tudo num wtype só: cada um traz o seu mapa de teclas, e o rofi (no X) segue com o do primeiro
keys() {
  local combo
  case $1 in toggle) combo=(-M alt -k space -m alt) ;; windows) combo=(-M logo -k t -m logo) ;; esac
  wtype "${combo[@]}" -s 4000 cc -s 1000 -k Escape -s 1500 dd
}
# O fundo escurecido aparece antes do cartão, ou no mesmo quadro: cada captura é um quadro só, com os dois
cat > /tmp/order.py <<'PY'
import subprocess, sys, time
def frame():
    data = subprocess.run(["grim", "-t", "ppm", "-"], capture_output=True).stdout
    pixels = data[-1280 * 720 * 3:]
    return [pixels[(y * 1280 + x) * 3 + 1] for y in range(8, 720, 16) for x in range(8, 1280, 16)]
base = frame()
bright = [i for i, v in enumerate(base) if v > 150]
if len(bright) < len(base) / 2:
    sys.exit("a janela de trás é escura: não dá para ver o fundo")
near = lambda a, b: abs(a - b) <= 6
# Pelo Sway, como no atalho: ele dá o DISPLAY ao rofi 1.7
subprocess.run(["swaymsg", "-q", "exec", "sway-launcher toggle"], check=True)
start, dim, card = time.monotonic(), None, None
while time.monotonic() - start < 5 and (dim is None or card is None):
    now, seen = (time.monotonic() - start) * 1000, frame()
    dark = sum(near(seen[i], base[i] * 0.55) for i in bright)
    same = sum(near(seen[i], base[i]) for i in bright)
    if dim is None and dark > len(bright) / 2:
        dim = now
    # O cartão: o que não é nem a janela de trás nem ela escurecida
    if card is None and len(bright) - dark - same > len(bright) / 50:
        card = now
subprocess.run(["pkill", "-u", sys.argv[1], "-x", "rofi"])
print(f"fundo {dim}, cartão {card} (ms)")
sys.exit(dim is None or card is None or dim > card)
PY
for i in 1 2 3 4 5; do
  clean; order=$(python3 /tmp/order.py "$me" 2>&1) && ok "abertura $i: o fundo vem antes do cartão" || bad "abertura $i: o cartão veio antes do fundo: $order"
done
for how in toggle windows; do
  for s in ${SURFACES:-none tray audio calendar drawer grid-menu dock}; do
    clean; surface $s
    [ $s = none ] || { ! types bb && ok "$how, $s: a superfície tem o teclado" || bad "$how, $s: a superfície não abriu"; }
    : > /tmp/typed; keys $how & typing=$!
    sleep 3; rofi_up && ok "$how, $s: o lançador abriu" || bad "$how, $s: o lançador não abriu"
    grim /out/launcher-$how-$s.png
    sleep 1.7; grep -q cc /tmp/typed && bad "$how, $s: o que se digita vai para a janela, e não para o lançador" || ok "$how, $s: o lançador tem o teclado"
    wait $typing; sleep 0.5
    # O menu de um app da grade prende o teclado, e com o rofi do Wayland a grade não fecha: um clique fora o fecha
    [ -n "$wayland" ] && [ $s = grid-menu ] && continue
    rofi_up && bad "$how, $s: o Esc não fecha o lançador" || ok "$how, $s: o Esc fecha o lançador"
    [ -z $wayland ] || [ $s != drawer ] || continue
    grep -q dd /tmp/typed && ok "$how, $s: o teclado volta à janela" || bad "$how, $s: o teclado não volta à janela"
  done
done
# Aberto de novo com ele no ar fecha, e um clique fora também
for s in none tray audio; do
  clean; surface $s; press; wait_for rofi_up; sleep 1.5; press
  wait_for rofi_gone && ok "$s: o atalho de novo fecha o lançador" || bad "$s: o atalho de novo não fecha o lançador"
  clean; surface $s; press; wait_for rofi_up; sleep 1.5; P move 60 650 click
  wait_for rofi_gone && ok "$s: um clique fora fecha o lançador" || bad "$s: um clique fora não fecha o lançador"
done
# Dois apertos seguidos sobre a grade não a trazem de volta, nem abrem dois
clean; surface drawer; press & press; sleep 3
[ -n "$wayland" ] || { [ ! -e $XDG_RUNTIME_DIR/sway-drawer.shown ] && ok "dois apertos: a grade fica fechada"; } || bad "dois apertos: a grade voltou"
[ "$(pgrep -u "$me" -xc rofi)" -le 1 ] && ok "dois apertos: no máximo um lançador" || bad "dois apertos: dois lançadores"
# O arquivo que uma grade morta deixou não abre outra nem prende o lançador
clean; pkill -KILL -u "$me" -x swaydesk-drawer; sleep 0.5; echo 1 > $XDG_RUNTIME_DIR/sway-drawer.shown
surface audio; press; wait_for rofi_up && ok "a grade morreu à vista: o lançador abre" || bad "a grade morreu à vista: o lançador não abre"
pgrep -u "$me" -x swaydesk-drawer > /dev/null && bad "a grade morreu à vista: o lançador abriu outra" || ok "a grade morreu à vista: nenhuma outra abre"
rm -f $XDG_RUNTIME_DIR/sway-drawer.shown
clean; swaymsg -q workspace 5; sleep 0.5; press; wait_for rofi_up && ok "área vazia: o lançador abre" || bad "área vazia: o lançador não abre"
clean; swaymsg -q workspace 1; sleep 0.3
# Bloquear com ele aberto o fecha: nenhum lançador na tela ao desbloquear, e o teclado é da janela. Com o swaylock, que a
# imagem tem (os outros bloqueios vão na rodada das VMs)
if command -v swaylock > /dev/null; then
  for s in none tray audio; do
    clean; surface $s; press; wait_for rofi_up; sleep 1
    # Um teclado novo antes de cada bloqueio: com o de antes, o segundo swaylock pode cair ("Unknown keymap format 0")
    new_keyboard; sleep 0.5
    : > "$XDG_RUNTIME_DIR/sway-lock.log"  # onde o sway-lock põe a saída do swaylock
    SWAY_LOCK_IMPL=swaylock sway-lock > /out/lock.log 2>&1 && pgrep -u "$me" -x swaylock > /dev/null && ok "bloqueio, $s: bloqueou" || bad "bloqueio, $s: não bloqueou"
    wait_for rofi_gone && ok "bloqueio, $s: o lançador fechou" || bad "bloqueio, $s: o lançador segue aberto"
    # Um swaylock que caiu deixa a sessão bloqueada sem ninguém para desbloquear: dito aqui, e não como teclado perdido
    pkill -USR1 -u "$me" -x swaylock || bad "bloqueio, $s: o swaylock caiu antes de desbloquear: $(tail -n 2 "$XDG_RUNTIME_DIR/sway-lock.log")"
    cp "$XDG_RUNTIME_DIR/sway-lock.log" "/out/swaylock-$s.log"
    sleep 1.5
    rofi_up && bad "bloqueio, $s: o lançador está na tela ao desbloquear" || ok "bloqueio, $s: nenhum lançador ao desbloquear"
    wait_for types ee && ok "bloqueio, $s: o teclado volta à janela" || bad "bloqueio, $s: o teclado não volta à janela"
  done
fi
# Dois monitores: o lançador abre no que está em foco, com a área vazia, com uma janela Wayland ou uma do X. O
# catcher escurece as duas telas: fecha-se antes da captura, e só o rofi muda a imagem
if [ -z "$wayland" ]; then  # o rofi do Wayland escolhe a tela ele mesmo, e o sway-launcher não o muda
clean; swaymsg -q create_output
swaymsg -q "output HEADLESS-1 position 0 0, output HEADLESS-2 resolution 1280x720 position 1280 0"; sleep 1
shot() { grim -o HEADLESS-$1 -t ppm - | md5sum; }
opens_on() {  # opens_on N: com o foco na tela N, só a imagem dela muda
  local a b on=
  a=$(shot 1); b=$(shot 2)
  swaymsg -q exec "sway-launcher toggle"; wait_for rofi_up || return 1; sleep 1
  pkill -u "$me" -f swaydesk-click-catcher; sleep 0.5
  [ "$a" = "$(shot 1)" ] || on=1; [ "$b" = "$(shot 2)" ] || on="$on 2"
  pkill -u "$me" -x rofi; wait_for rofi_gone; sleep 0.5
  [ "$on" = "$1" ] || [ "$on" = " $1" ] || { echo "         mudou: ${on:-nenhuma}"; return 1; }
}
for kind in empty wayland x11; do
  pids=
  if [ $kind != empty ]; then
    for n in 1 2; do
      swaymsg -q "focus output HEADLESS-$n, workspace $((n + 6))"
      if [ $kind = x11 ]; then
        swaymsg -q exec "env GDK_BACKEND=x11 python3 /tmp/other.py"
      else
        python3 /tmp/other.py > /dev/null 2>&1 &
      fi
      sleep 1.5
    done
    pids=other.py
  fi
  for n in 1 2 1; do
    swaymsg -q "focus output HEADLESS-$n"; [ $kind = empty ] && swaymsg -q "workspace $((n + 2))"; sleep 0.5
    opens_on $n && ok "dois monitores, $kind, foco na tela $n: o lançador abre nela" || bad "dois monitores, $kind, foco na tela $n: o lançador abre em outra"
  done
  [ -z "$pids" ] || pkill -u "$me" -f /tmp/other.py
  sleep 0.5
done
swaymsg -q output HEADLESS-2 disable; swaymsg -q workspace 1; sleep 0.5
fi
# O menu da sessão não cede: o lançador não abre preso por cima dele
[ -z $wayland ] || exit $fail
surface session; press; sleep 3; rofi_up && bad "menu da sessão: o lançador abriu sem o teclado" || ok "menu da sessão: o lançador não abre"
exit $fail
