#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Uma superfície com o teclado exclusivo cuja saída some (monitor desligado e ligado, cabo): o Sway 1.10 não a fecha
# nem a move, e ela ficava sem ser vista, com o teclado. Menu da sessão, painel de captura, popup de clipboard, popup
# de Bluetooth, grade, alternador e menu da dock fecham e devolvem o teclado; a confirmação fecha também (como o Cancelar).
# No Sway 1.12 uma superfície pode, em vez disso, ir para uma tela e seguir à vista. Também no Arch (swaydesk-smoke:arch,
# com os binários do Arch).
# Os binários que a suíte monta: swaydesk-session-menu swaydesk-capture swaydesk-clipboard-popup
# swaydesk-bluetooth-popup swaydesk-drawer swaydesk-switcher swaydesk-dock swaydesk-vpointer.
# Sai com 1 se algum caso falhar. Roda em swaydesk-smoke:debian13:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     $(for c in session-menu capture clipboard-popup bluetooth-popup drawer switcher dock vpointer; do
#         echo "-v $PWD/rust/target/debian13/release/swaydesk-$c:/bin/swaydesk-$c:ro"; done) \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-output-gone.sh
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-gone.sh

# Fecha com o Esc e diz se isso mudou a tela: uma superfície de tela cheia que estava desenhada some de uma saída
# (o get_outputs do Sway não lista as camadas aqui)
# Uma saída recém-religada e não repintada prende o grim: um fundo de novo força o quadro
grab() {  # grab SAÍDA ARQUIVO
  for _ in 1 2 3; do
    swaymsg -q 'output * bg #e0e0e0 solid_color'
    timeout 4 grim -o "$1" -t ppm "$2" && return
  done
}
shoot() { grab HEADLESS-1 /tmp/$1-1.ppm; grab HEADLESS-2 /tmp/$1-2.ppm; }
changed() {
  python3 - <<'PY'
import sys
def pixels(name):
    return open(f"/tmp/{name}.ppm", "rb").read().split(maxsplit=4)[4]
for n in (1, 2):
    a, b = pixels(f"before-{n}"), pixels(f"after-{n}")
    total = len(a) // 3
    moved = sum(1 for i in range(0, total * 3, 3 * 97) if max(abs(a[i + k] - b[i + k]) for k in range(3)) > 25)
    if moved > total // 97 // 5:
        sys.exit(0)
sys.exit(1)
PY
}
was_visible() { shoot before; wtype -k Escape; sleep 1; shoot after; changed; }
# closed_or_visible NOME PID: fechou, ou o compositor a levou para uma saída (Sway 1.12) e o Esc a fecha
closed_or_visible() {
  if dead $2; then
    ok "$1: fecha"
  else
    check "$1: segue aberta só se à vista" was_visible
    check "$1: à vista, o Esc fecha" dead $2
  fi
}

gone_case() {  # gone_case NOME COMANDO...: abre na saída 1, ela pisca; fecha (ou segue à vista) e o teclado volta
  local name=$1; shift
  open_on_1 "$@"
  kill -0 $pid 2>/dev/null || { fail "$name não abriu"; return; }
  blink
  closed_or_visible "$name" $pid
  : > /tmp/actions
  keyboard_back "$name"
  kill $pid 2>/dev/null; wait $pid 2>/dev/null
}
# Controle: sem superfície nenhuma, a janela recebe a tecla, antes e depois de a saída piscar
swaymsg -q '[app_id=typer] move container to output HEADLESS-1, focus'; sleep 1
keyboard_back "controle"
blink
keyboard_back "controle depois de piscar"
swaymsg -t get_tree | grep -c typer > /dev/null || fail "a janela de teste sumiu"

# Controle: com o menu à vista, a tecla roda a ação (o teste enxerga uma ação)
open_on_1 "$menu"; wtype l; sleep 1
check "controle: a tecla l no menu à vista roda o bloqueio" grep -qx lock /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
# A tecla logo depois de a saída cair, antes de a superfície fechar
open_on_1 "$menu"; swaymsg -q output HEADLESS-1 disable; wtype l; sleep 1.5
# No Sway 1.12 o menu já está à vista na outra saída, e a tecla vale
if ! no_actions; then swaymsg -q output HEADLESS-1 enable; sleep 1; shoot before; kill $pid 2>/dev/null; sleep 1; shoot after
  check "tecla logo depois de a saída cair: só rodou com o menu à vista" changed
else ok "tecla logo depois de a saída cair: nada roda"; fi
swaymsg -q output HEADLESS-1 enable; sleep 1; kill $pid 2>/dev/null; wait $pid 2>/dev/null

# Religada a saída, sem tocar no foco: a letra do bloqueio só vale num menu à vista
open_on_1 "$menu"; blink; shoot before; wtype l; sleep 1; shoot after
if has_actions; then check "tecla depois de religar: só rodou com o menu à vista" changed
else ok "tecla depois de religar: nada roda"; fi
kill $pid 2>/dev/null; wait $pid 2>/dev/null

gone_case "menu" "$menu"
gone_case "captura" "$HOME/.local/bin/swaydesk-capture" shot
gone_case "clipboard" "$HOME/.local/bin/swaydesk-clipboard-popup"

# A outra saída pisca: nada muda
open_on_1 "$menu"
swaymsg -q output HEADLESS-2 disable; sleep 1.5; swaymsg -q output HEADLESS-2 enable; sleep 1.5
check "a outra saída pisca: o menu segue aberto" kill -0 $pid
wtype -k Escape; sleep 1
check "a outra saída pisca: o Esc ainda fecha" dead $pid
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# Uma piscada mais curta que a espera: no 1.10 a superfície não volta a entrar em saída nenhuma, e fecha
open_on_1 "$menu"
swaymsg -q output HEADLESS-1 disable; sleep 0.1; swaymsg -q output HEADLESS-1 enable; sleep 2
closed_or_visible "piscada curta" $pid
keyboard_back "piscada curta"
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# Um pareamento em curso adia o fechamento do popup de Bluetooth. Com uma saída só, desligada e ligada: o popup volta,
# sem o teclado, e o erro é visto, venha ele depois, antes ou enquanto ela está desligada
popup=$HOME/.local/bin/swaydesk-bluetooth-popup
other() { grab HEADLESS-1 /tmp/$1.ppm; sha256sum < /tmp/$1.ppm; }
off_on() { swaymsg -q output HEADLESS-1 disable; sleep 1.5; swaymsg -q output HEADLESS-1 enable; sleep 1.5; }
pair_start() {
  : > /tmp/bluez.log
  DBUS_SESSION_BUS_ADDRESS=$DBUS_SYSTEM_BUS_ADDRESS python3 /repo/rust/scripts/fake-bluez.py >/tmp/bluez.log 2>&1 & bluez=$!
  wait_for grep -q ready /tmp/bluez.log
  swaymsg -q focus output HEADLESS-1
  "$popup" >>/tmp/app.log 2>&1 & pid=$!; sleep 3
  # o clique na linha do aparelho novo pareia
  /bin/swaydesk-vpointer --size 1280x720 move 1015 192 click sleep 500
  wait_for grep -q '^Pair' /tmp/bluez.log
  check "$1: o pareamento começa" grep -q '^Pair' /tmp/bluez.log
}
pair_end() {  # à vista com o erro; fecha depois de o mostrar
  check "$1: o popup segue" kill -0 $pid
  with=$(other with); cp /tmp/with.ppm /out/bluetooth-error.ppm
  ticks=150 wait_for dead $pid
  check "$1: fecha depois de mostrar o erro" dead $pid
  check "$1: o popup estava à vista" test "$with" != "$(other without)"
  kill $pid $bluez 2>/dev/null; wait $pid $bluez 2>/dev/null
}
if [ -x "$popup" ]; then
  dbus-daemon --session --fork --address=unix:path=/tmp/system-bus
  export DBUS_SYSTEM_BUS_ADDRESS=unix:path=/tmp/system-bus
  swaymsg -q output HEADLESS-2 disable
  pair_start "erro depois"; off_on
  swaymsg -q '[app_id=typer] move container to output HEADLESS-1, focus'
  keyboard_back "erro depois"
  kill -USR1 $bluez; sleep 2; pair_end "erro depois"
  pair_start "erro antes"; kill -USR1 $bluez; sleep 2; off_on; pair_end "erro antes"
  pair_start "erro com a saída caindo"; swaymsg -q output HEADLESS-1 disable; kill -USR1 $bluez; sleep 1.5
  swaymsg -q output HEADLESS-1 enable; sleep 1.5; pair_end "erro com a saída caindo"
  unset DBUS_SYSTEM_BUS_ADDRESS
  swaymsg -q output HEADLESS-2 enable; sleep 1
fi

# A grade: residente, fica no ar e se esconde
swaymsg -q focus output HEADLESS-1
"$HOME/.local/bin/swaydesk-drawer" start >>/tmp/app.log 2>&1 & drawer=$!
sleep 2
shown() { [ -e "$XDG_RUNTIME_DIR/sway-drawer.shown" ]; }
hidden() { ! shown; }
"$HOME/.local/bin/swaydesk-drawer"; wait_for shown
check "a grade abre" shown
blink
if shown; then
  check "a grade segue aberta só se à vista" was_visible
fi
check "a grade se esconde" hidden
check "a grade segue residente" kill -0 $drawer
keyboard_back "grade"
swaymsg -q focus output HEADLESS-1; "$HOME/.local/bin/swaydesk-drawer"; wait_for shown
check "a grade abre de novo" shown
# Escondida e reaberta logo depois de a saída cair: vale a abertura nova, com o teclado
"$HOME/.local/bin/swaydesk-drawer"; sleep 1  # fecha a que abriu acima
swaymsg -q focus output HEADLESS-1; "$HOME/.local/bin/swaydesk-drawer"; sleep 1
swaymsg -q output HEADLESS-1 disable; "$HOME/.local/bin/swaydesk-drawer"; "$HOME/.local/bin/swaydesk-drawer"; sleep 1.5
check "grade reaberta logo depois: segue aberta" shown
wtype -k Escape; sleep 1
check "grade reaberta logo depois: recebe o Esc" hidden
swaymsg -q output HEADLESS-1 enable; sleep 1.5
kill $drawer; wait $drawer 2>/dev/null

# O alternador (o 1.10 não mostrou o defeito nele; fica como regressão): o cartão aberto (sem soltar o Alt, o clique ou o prazo o fechariam)
WAYLAND_DEBUG=1 SWAY_SWITCHER_SHOW_MS=50 SWAY_SWITCHER_FOCUS_MS=30000 "$HOME/.local/bin/swaydesk-switcher" daemon >/tmp/switcher.log 2>&1 & switcher=$!
sleep 1
swaymsg -q focus output HEADLESS-2; python3 -c 'import gi; gi.require_version("Gtk","3.0"); from gi.repository import Gtk; w=Gtk.Window(title="B"); w.show(); Gtk.main()' 2>/dev/null & other=$!
sleep 1
swaymsg -q '[app_id=typer] move container to output HEADLESS-1, focus'
"$HOME/.local/bin/swaydesk-switcher" next; sleep 1
card() { grep -c "$1" /tmp/switcher.log; }
check "alternador: o cartão abre" test "$(card 'get_layer_surface(')" -ge 1
blink
keyboard_back "alternador"
# Destruída, a superfície não tem mais o teclado (o get_outputs não lista as camadas aqui)
check "alternador: o cartão fechou" test "$(card 'zwlr_layer_surface_v1[#@][0-9]*\.destroy')" -ge "$(card 'get_layer_surface(')"
check "alternador: segue residente" kill -0 $switcher
kill $switcher $other; wait $switcher $other 2>/dev/null

# O menu da dock (botão direito num item): a dock pega o teclado, e a saída dele some
mkdir -p "$HOME/.local/share/applications" "$HOME/.local/share/sway-dock"
printf '[Desktop Entry]\nType=Application\nName=Dock test app\nExec=true\nIcon=utilities-terminal\n' \
  > "$HOME/.local/share/applications/dock-test-app.desktop"
echo dock-test-app > "$HOME/.local/share/sway-dock/pinned"
swaymsg -q '[app_id=typer] move container to output HEADLESS-2'; swaymsg -q focus output HEADLESS-1
"$HOME/.local/bin/swaydesk-dock" >/tmp/dock.log 2>&1 & dock=$!
sleep 3
/bin/swaydesk-vpointer --size 2560x720 move 583 681 sleep 300 click right sleep 800
kill -USR2 "$(cat "$XDG_RUNTIME_DIR/sway-dock.pid")"; sleep 0.3
check "menu da dock: abre" grep -q "menu=on screen" /tmp/dock.log
swaymsg -q output HEADLESS-1 disable; sleep 1.5
swaymsg -q '[app_id=typer] move container to output HEADLESS-2, focus'
keyboard_back "menu da dock"
check "menu da dock: a dock segue no ar" kill -0 $dock
swaymsg -q output HEADLESS-1 enable; sleep 1.5
kill $dock; wait $dock 2>/dev/null

# A confirmação do lançador (--wait) fecha com a saída dela, como o Cancelar
open_on_1 "$menu" --confirm poweroff --wait
blink
# No 1.10 ela tem de fechar (como o Cancelar); do 1.12 em diante o Sway a pode levar para uma tela, à vista
if swaymsg -t get_version | grep -q '1\.10'; then check "confirmação --wait: fecha com a saída" dead $pid
else closed_or_visible "confirmação --wait" $pid; fi
check "confirmação --wait: nada roda" no_actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

grep -q "CRITICAL\|panicked" /tmp/app.log && { fail "avisos no log"; grep "CRITICAL\|panicked" /tmp/app.log; }
exit $failed
