# A sessão headless e os auxiliares do headless-output-gone.sh e do headless-unseen.sh (com ". ")
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg LANG=C.UTF-8
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" /tmp/fake && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
rm -f "$HOME/.local/bin/session-action"
printf '#!/bin/sh\necho "$1" >> /tmp/actions\n' > "$HOME/.local/bin/session-action"
printf '#!/bin/sh\necho "$*" >> /tmp/notices\n' > /tmp/fake/notify-send
printf '#!/bin/sh\n[ "$1" = list ] && printf "1\\ttexto\\n"\n' > /tmp/fake/cliphist
chmod +x "$HOME/.local/bin/session-action" /tmp/fake/*
export PATH=/tmp/fake:$PATH WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2
printf 'output HEADLESS-1 mode 1280x720 position 0 0\noutput HEADLESS-2 mode 1280x720 position 1280 0\noutput * bg #e0e0e0 solid_color\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
wtype -s 3600000 -k F24 & kbd=$!  # um teclado que fica: um wtype novo manda a tecla antes de o cliente o ligar
trap 'kill $keeper $kbd 2>/dev/null' EXIT

failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
check() { local what=$1; shift; "$@" && ok "$what" || fail "$what"; }
dead() { ! kill -0 "$1" 2>/dev/null; }
no_actions() { [ ! -s /tmp/actions ]; }
has_actions() { [ -s /tmp/actions ]; }
# A janela com o foco na saída que pisca (como na VM). Depois de piscar, primeiro as teclas sem comando de foco (nenhuma
# superfície invisível pode agir com elas), e só então o foco nela
cat > /tmp/typer.py <<'PY'
import sys

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
name = sys.argv[1] if len(sys.argv) > 1 else "typer"
GLib.set_prgname(name)
w = Gtk.Window(title=name)
w.connect("key-press-event", lambda _w, e: open(f"/tmp/{name}.typed", "a").write(e.string) and True)
w.connect("destroy", Gtk.main_quit)
w.show()
Gtk.main()
PY
swaymsg -q focus output HEADLESS-1
python3 /tmp/typer.py 2>/dev/null &
# keyboard_back NOME: uma janela nova, sem comando de foco, recebe a letra. Só prova que o teclado não ficou preso para
# as janelas: o Sway 1.10 o dá a uma janela nova mesmo com a superfície invisível no ar, e o que ela ainda faria com as
# teclas é conferido à parte
keyboard_back() {
  rm -f /tmp/fresh.typed
  python3 /tmp/typer.py fresh 2>/dev/null & local fresh=$!
  wait_for swaymsg -q '[app_id=fresh] mark fresh'; sleep 0.5
  wtype q; sleep 0.5
  local got; got=$(cat /tmp/fresh.typed 2>/dev/null)
  [ "$got" = q ] && ok "$1: o teclado volta para as janelas" || fail "$1: a janela nova recebeu '$got'"
  kill $fresh; wait $fresh 2>/dev/null
  swaymsg -q '[app_id=typer] focus'
}
wait_for swaymsg -q '[app_id=typer] focus'
open_on_1() { swaymsg -q '[app_id=typer] move container to output HEADLESS-1, focus'; : > /tmp/actions; : > /tmp/notices; "$@" >>/tmp/app.log 2>&1 & pid=$!; sleep 2; }
blink() { swaymsg -q output HEADLESS-1 disable; sleep 1.5; swaymsg -q output HEADLESS-1 enable; sleep 1.5; }
menu=$HOME/.local/bin/swaydesk-session-menu
