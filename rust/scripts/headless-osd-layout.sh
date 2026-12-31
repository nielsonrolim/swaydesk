#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# O layout no indicador da tela (swaydesk-osd-bar), num Sway headless com dois monitores e os atalhos de verdade do perfil
# swaydesk. Roda no contêiner swaydesk-smoke:debian13, com o repositório em /repo, o binário em /bin e uma pasta gravável
# em /out (as capturas):
#
#   docker run --rm --init --memory 4g --memory-swap 4g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-osd-bar:/bin/swaydesk-osd-bar:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-main-stack:/bin/swaydesk-main-stack:ro -v /tmp/out:/out \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-osd-layout.sh
#
# Os casos: cada layout aparece e some; na tela em foco; a tecla apertada depressa para no último; uma janela solta não
# mostra nada; a janela que muda de tela ou fecha, e o volume logo em seguida; e o layout muda sem o indicador. No fim, o Claro, o Misto e
# o Escuro, trocados com o indicador aberto: o fundo do cartão e o contraste. OSD_MODE=light|mixed|dark roda os outros casos num deles. Sai
# com 1 se algum falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
OSD_BG=${OSD_BG:-#202024}
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg LANG=${OSD_LANG:-C.UTF-8}
mkdir -p "$HOME/.local/bin" "$HOME/.local/share" "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
ln -s /repo/home/.local/share/locale "$HOME/.local/share/locale"
cp /repo/home/.local/bin/sway-osd "$HOME/.local/bin/"
# O estilo, como o app Tema o grava: Claro, Misto (janelas claras, o resto escuro) ou Escuro
look() {
  case $1 in
    light) set -- Adwaita true ;; mixed) set -- Adwaita false ;; dark) set -- Adwaita-dark false ;;
    *) echo "OSD_MODE: light, mixed or dark, not '$1'" >&2; exit 2 ;;
  esac
  printf 'gtk_theme = "%s"\nlight_components = %s\n' "$1" "$2" > "$HOME/.config/swaydesk/config.toml"
}
[ -z "${OSD_MODE:-}" ] || look "$OSD_MODE"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2
cat > /tmp/sway.conf <<C
output * resolution 1280x720
output HEADLESS-1 position 0 0 bg $OSD_BG solid_color
output HEADLESS-2 position 1280 0 bg $OSD_BG solid_color
default_border none
set \$mod Mod4
set \$bin ~/.local/bin
$(grep -h 'sway-osd layout' /repo/home/.config/sway/keys/swaydesk.conf)
C
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
wtype -s 3600000 -k F24 & keeper=$!
failed=0
check() { local what=$1; shift; if "$@"; then printf 'ok      %s\n' "$what"; else printf 'FALHOU  %s\n' "$what"; failed=1; fi; }
window() {
  # Numa imagem sem o GTK 3 do Python, um terminal
  python3 -c 'import gi; gi.require_version("Gtk", "3.0")' 2>/dev/null || { foot -T "$1" -o "colors-dark.background=${OSD_BG#\#}" sleep 300 > "/tmp/window-$1.log" 2>&1 & opened "$1"; return; }
  python3 - "$1" "$OSD_BG" <<'PY' > "/tmp/window-$1.log" 2>&1 &
import sys, gi
gi.require_version("Gdk", "3.0"); gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GLib, Gtk
GLib.set_prgname(sys.argv[1])
css = Gtk.CssProvider(); css.load_from_data(b"window { background: %s; }" % sys.argv[2].encode())
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), css, 900)
w = Gtk.Window(title=sys.argv[1]); w.connect("destroy", Gtk.main_quit); w.show_all(); Gtk.main()
PY
  opened "$1"
}
opened() {
  wait_for sh -c "swaymsg -r -t get_tree | grep -q '\"name\": \"$1\"'" && return
  printf 'FALHOU  a janela %s não abriu\n' "$1"; cat "/tmp/window-$1.log"; exit 1
}
key() { timeout 9 wtype -M logo -k bracketright -m logo; }
# As telas em que o indicador está: o lugar dele não é mais o fundo (o Sway 1.10 não lista as superfícies do layer-shell)
spot() { grim -g "$1,560 200x90" - | md5sum; }
where() {
  local on=
  [ "$(spot 540)" = "$clear1" ] || on=HEADLESS-1
  [ "$(spot 1820)" = "$clear2" ] || on="$on${on:+ }HEADLESS-2"
  echo "$on"
}
there() { [ "$(where)" = "$1" ]; }
layout() { swaymsg -r -t get_workspaces > /dev/null; swaymsg -r -t get_tree | python3 -c '
import json, sys
def walk(n, around):
    if n["focused"]: print(around if n.get("pid") else n["layout"]); return
    for c in n["nodes"] + n["floating_nodes"]: walk(c, n["layout"])
walk(json.load(sys.stdin), "")'; }
# O cartão como estava antes de sumir: o que a pessoa lê por último
last_card() {
  wait_for there HEADLESS-1 || return 1
  while grim -g "440,540 400x120" "$1.new" && there HEADLESS-1; do mv "$1.new" "$1"; done
}
is_layout() { [ "$(layout)" = "$1" ]; }

swaymsg -q focus output HEADLESS-1; window um; window dois
sleep 0.5; clear1=$(spot 540) clear2=$(spot 1820)
key; check "sem o indicador, o layout muda" wait_for is_layout splitv
"$HOME/.local/bin/sway-osd" layout; check "e o aviso não falha" [ $? = 0 ]
/bin/swaydesk-osd-bar 2> /tmp/osd.log & bar=$!
for _ in $(seq $ticks); do [ -s "$XDG_RUNTIME_DIR/sway-osd-bar.pid" ] && break; sleep 0.1; done
sleep 0.5
shots=0
for want in stacked tabbed splith splitv; do
  key
  check "$want: aparece na tela em foco" wait_for there HEADLESS-1
  grim -o HEADLESS-1 "/out/osd-${OSD_NAME:-escuro}-$want.png" && shots=$((shots + 1))
  check "$want: é o que o Sway aplicou" is_layout $want
  check "$want: some" wait_for there ""
done
check "quatro capturas" [ $shots = 4 ]
different() { [ "$(md5sum /out/osd-${OSD_NAME:-escuro}-{splith,splitv,stacked,tabbed}.png | cut -d' ' -f1 | sort -u | wc -l)" = 4 ]; }
check "um desenho para cada" different

# Depressa: seis vezes seguidas (de splitv a splith), e o que fica na tela é o último
for _ in 1 2 3 4 5 6 7; do key; done
sleep 0.3
check "depressa: para no último" is_layout splith
grim -o HEADLESS-1 /tmp/fast.png
wait_for there ""
key; key; key; key; sleep 0.3; grim -o HEADLESS-1 /tmp/again.png   # uma volta inteira: o mesmo layout, o mesmo desenho
check "depressa: o desenho é o do último" cmp -s /tmp/fast.png /tmp/again.png

# Um grupo inteiro em foco (focus parent): o Sway muda o layout em volta dele, e não o de dentro
wait_for there ""
swaymsg -q layout splith; swaymsg -q splitv; swaymsg -q focus parent
swaymsg -r -t get_tree > /tmp/group.json
swaymsg -q 'layout tabbed; exec ~/.local/bin/sway-osd layout'
check "grupo em foco: aparece" wait_for there HEADLESS-1
grim -g "440,540 400x120" /tmp/group.png
echo "        a árvore: $(swaymsg -r -t get_tree | python3 -c '
import json, sys
def walk(n, path):
    if n["focused"]: print(" > ".join(path + [n["type"] + ":" + n["layout"]])); return
    for c in n["nodes"] + n["floating_nodes"]: walk(c, path + [n["type"] + ":" + n["layout"]])
walk(json.load(sys.stdin), [])')"
wait_for there ""
swaymsg -q focus child; swaymsg -q split none; swaymsg -q layout tabbed; "$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1
grim -g "440,540 400x120" /tmp/tabs.png
check "grupo em foco: mostra o layout que mudou (Abas)" cmp -s /tmp/group.png /tmp/tabs.png
cp /tmp/group.png "/out/grupo-${OSD_NAME:-escuro}.png"

# Na outra tela logo em seguida, com o cartão ainda na primeira: o indicador muda de tela
check "o cartão ainda está na primeira tela" there HEADLESS-1
swaymsg -q focus output HEADLESS-2; key
check "na outra tela, aparece só nela" wait_for there HEADLESS-2
wait_for there ""
# Com o principal e pilha, que desfaz logo depois um layout em volta das janelas dele: o cartão termina no que ficou
swaymsg -q '[title="^(um|dois)$"] focus'; swaymsg -q focus output HEADLESS-1; swaymsg -q layout splith; wait_for there ""
/bin/swaydesk-main-stack 2> /tmp/main-stack.log & stack=$!
sleep 1; swaymsg -q focus left; before=$(layout)
"$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1; sleep 0.3; grim -g "440,540 400x120" /tmp/arranged.png; wait_for there ""
for command in 'layout splitv' 'split toggle' 'layout toggle splith splitv stacking tabbed'; do
  for _ in 1 2 3; do
    swaymsg -q "$command; exec ~/.local/bin/sway-osd layout"
    last_card /tmp/now.png; now=$(layout)
    if [ "$now" = "$before" ]; then check "principal e pilha ($command): o cartão é o do layout que ficou" cmp -s /tmp/arranged.png /tmp/now.png
    else echo "        ($command: ficou $now)"; fi
    wait_for there ""
  done
done
# Com um grupo em foco (focus parent), que o principal e pilha refaz: o cartão não some
# Começa de novo, para a pilha ter três janelas: numa pilha de uma só, o focus parent chega à área
kill $stack; wait $stack 2>/dev/null
swaymsg -q '[title="^um$"] focus'; window quatro; window cinco
/bin/swaydesk-main-stack 2>> /tmp/main-stack.log & stack=$!
sleep 1.5
for _ in 1 2 3; do
  swaymsg -q '[title="^quatro$"] focus'; swaymsg -q focus parent
  swaymsg -q 'layout splitv; exec ~/.local/bin/sway-osd layout'
  check "principal e pilha, grupo em foco: o cartão aparece" last_card /tmp/now.png
  check "e termina no layout em volta do grupo" cmp -s /tmp/arranged.png /tmp/now.png
  # Falhou uma vez em cerca de 120, sem causa achada: o que explica a próxima
  cmp -s /tmp/arranged.png /tmp/now.png || { cp /tmp/arranged.png /out/grupo-esperado.png; cp /tmp/now.png /out/grupo-visto.png
    swaymsg -r -t get_tree > /out/grupo-arvore.json; cat /tmp/main-stack.log; }
  wait_for there ""
done
swaymsg -q '[title="^(quatro|cinco)$"] kill'; sleep 1
kill $stack; wait $stack 2>/dev/null
# O foco vai para a outra tela logo depois da tecla: o cartão continua o da janela que mudou
swaymsg -q '[title="^um$"] focus'; swaymsg -q layout tabbed; "$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1; sleep 0.1
grim -g "440,540 400x120" /tmp/tabs2.png; swaymsg -q focus output HEADLESS-2; sleep 0.7
check "o foco muda depois da tecla: o cartão fica" there HEADLESS-1
grim -g "440,540 400x120" /tmp/tabs3.png; check "e com o mesmo layout" cmp -s /tmp/tabs2.png /tmp/tabs3.png
wait_for there ""; swaymsg -q '[title="^um$"] focus'; swaymsg -q layout splith
# A janela vai para a outra tela logo depois da tecla: o cartão continua o do layout que mudou, e não o de lá
swaymsg -q '[title="^um$"] focus'; swaymsg -q layout tabbed
"$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1; swaymsg -q move container to output HEADLESS-2; sleep 0.7
grim -g "440,540 400x120" /tmp/tabs4.png; check "a janela muda de tela: o cartão fica, com o layout que a tecla mudou" cmp -s /tmp/tabs2.png /tmp/tabs4.png
swaymsg -q '[title="^um$"] move container to output HEADLESS-1'; wait_for there ""; swaymsg -q '[title="^um$"] focus'; swaymsg -q layout splith
# A janela fecha: o cartão some logo, antes de completar 1 s. Três tentativas, que uma máquina ocupada demora; sem isso,
# nenhuma terminaria antes
soon=no
for i in 1 2 3; do
  window "breve$i"; wait_for there ""; started=$(date +%s%N)
  "$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1; swaymsg -q "[title=\"^breve$i\$\"] kill"
  while ! there "" && [ $(($(date +%s%N) - started)) -lt 3000000000 ]; do :; done
  took=$((($(date +%s%N) - started) / 1000000)); echo "        fechada: o cartão sumiu em $took ms"
  [ $took -lt 1000 ] && { soon=yes; break; }
done
check "a janela fecha: o cartão some logo" [ $soon = yes ]
swaymsg -q '[title="^um$"] focus'
# O volume logo depois do layout: uma leitura do layout que ainda viria não cobre a barra
echo "volume 70" > "$XDG_RUNTIME_DIR/sway-osd-bar.state"; kill -USR1 $(cat "$XDG_RUNTIME_DIR/sway-osd-bar.pid")
wait_for there HEADLESS-1; sleep 0.5; grim -g "440,540 400x120" /tmp/volume.png; wait_for there ""
"$HOME/.local/bin/sway-osd" layout; wait_for there HEADLESS-1
echo "volume 70" > "$XDG_RUNTIME_DIR/sway-osd-bar.state"; kill -USR1 $(cat "$XDG_RUNTIME_DIR/sway-osd-bar.pid")
swaymsg -q layout stacking; sleep 0.75; grim -g "440,540 400x120" /tmp/volume2.png
check "o volume depois do layout: a barra fica" cmp -s /tmp/volume.png /tmp/volume2.png
swaymsg -q layout splith; wait_for there ""
# Uma janela solta não tem layout: o Sway recusa o comando, e nada aparece
swaymsg -q focus output HEADLESS-2; window tres; check "a janela fica solta" swaymsg -q floating enable; sleep 0.3; clear2=$(spot 1820); key; sleep 0.5
check "numa janela solta, nada aparece" there ""
swaymsg -q floating disable; sleep 0.5; clear2=$(spot 1820)
# Depois do layout, o volume volta a ter a barra
echo "volume 70" > "$XDG_RUNTIME_DIR/sway-osd-bar.state"; kill -USR1 $(cat "$XDG_RUNTIME_DIR/sway-osd-bar.pid")
check "o volume continua aparecendo" wait_for there HEADLESS-2
sleep 0.3; grim -o HEADLESS-2 "/out/osd-${OSD_NAME:-escuro}-volume.png"
# O estilo trocado com o indicador aberto: o cartão seguinte já vem nele, e legível
card_is() {  # claro ou escuro: a cor mais comum em volta do nome do layout, e o maior contraste dela com ele
  python3 - "$1" "$2" <<'PY'
import sys
from collections import Counter
data = open(sys.argv[2], "rb").read().split(maxsplit=4)
pixels = data[4] if data[3] == b"255" else b""
colors = Counter(zip(pixels[::3], pixels[1::3], pixels[2::3]))
def light(color):
    parts = [c / 255 for c in color]
    parts = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in parts]
    return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2]
back = colors.most_common(1)[0][0]
ratio = max((max(light(c), light(back)) + 0.05) / (min(light(c), light(back)) + 0.05) for c in colors)
print("        o fundo do cartão: #%02x%02x%02x, contraste %.1f:1" % (*back, ratio))
sys.exit(not ((light(back) > 0.6 if sys.argv[1] == "claro" else light(back) < 0.05) and ratio >= 4.5))
PY
}
swaymsg -q '[title="^um$"] focus'; swaymsg -q focus output HEADLESS-1
# Sempre as Abas, para o nome ficar no mesmo lugar: a captura é só dele, sem o desenho nem o fundo da tela
for want in light:claro mixed:escuro light:claro dark:escuro; do
  wait_for there ""; look "${want%:*}"; sleep 1; swaymsg -q layout tabbed; "$HOME/.local/bin/sway-osd" layout
  check "${want%:*}: o cartão aparece" wait_for there HEADLESS-1
  sleep 0.3; grim -t ppm -g "652,588 36x32" /tmp/look.ppm; grim -o HEADLESS-1 "/out/osd-look-${want%:*}.png"
  check "${want%:*}: o cartão fica ${want#*:}, e legível" card_is "${want#*:}" /tmp/look.ppm
done
check "sem avisos no log" [ "$(grep -v 'Locale not supported\|session bus\|gtk-interface-color-scheme\|fallback\|^$' /tmp/osd.log | grep -c 'WARNING\|CRITICAL\|panicked')" = 0 ]
[ $failed = 0 ] || cat /tmp/osd.log
kill $bar $keeper 2>/dev/null
exit $failed
