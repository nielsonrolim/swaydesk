#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Testa o painel Janelas e as teclas especiais da Central (swaydesk-settings) num Sway headless que lê o config.d, com
# o Sway de verdade conferindo cada gravação. Roda dentro do contêiner swaydesk-smoke:debian13:
#
#   docker run --rm --memory 10g --memory-swap 10g -u 64000:64000 -e HOME=/tmp -v passwd-64000:/etc/passwd:ro \
#     -v $PWD/rust/target/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     -v $PWD:/repo:ro -v $PWD/rust/target/release/swaydesk-settings:/bin/swaydesk-settings:ro \
#     -v /tmp/out:/out swaydesk-smoke:debian13 /repo/rust/scripts/headless-settings-windows.sh
#
# Os casos: o --panel sway abre o Janelas; uma mudança grava só a linha dela, no arquivo dividido com o Sway Tweaks, e
# muda a sessão na hora; as outras linhas ficam; o Restaurar tira a linha; o que outro programa grava aparece com a
# página aberta; um valor do 99-local.conf trava o controle; com a trava na mão de outro, nada é gravado pela metade; o
# Caps Lock muda a lista de opções onde ela está, no 80-input.conf, ou no arquivo dividido, e chega ao teclado; uma lista
# noutro arquivo, numa variável ou com espaços não se perde, nem uma num arquivo que o config não lê; um número digitado aos poucos fica como a pessoa digitou.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=${HOME:-/tmp} XDG_RUNTIME_DIR=/tmp/xdg-settings-windows
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
bin=/bin/swaydesk-settings
app_id=org.swaydesktop.Settings
failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }

conf=$HOME/.config/sway/config.d
shared=$conf/40-sway-tweaks.conf
input=$conf/80-input.conf
mkdir -p "$conf" "$HOME/.config/swaydesk"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 GTK_A11Y=none
cat > "$HOME/.config/sway/config" <<'CONF'
output HEADLESS-1 resolution 1280x1000
set $mod Mod4
default_border pixel 3
default_floating_border pixel 3
gaps inner 5
gaps outer 5
smart_borders on
for_window [app_id="org.swaydesktop.Settings"] fullscreen enable
floating_modifier $mod normal
workspace "3: a.b" gaps inner 20
include ~/.config/sway/config.d/*
CONF
# Uma linha que nenhum dos dois apps conhece fica como está, também com uma variável do config principal
printf '# minha linha\nmouse_warping   container\ngaps outer 9\ndefault_floating_border none\nbindsym $mod+F12 nop\n' > "$shared"
# O programa da organização automática, falso: anota a chamada, que vem pelo Sway
mkdir -p "$HOME/.local/bin"
printf '#!/bin/sh\necho "autotiling $*" >> /tmp/calls\n' > "$HOME/.local/bin/sway-autotiling"
chmod +x "$HOME/.local/bin/sway-autotiling"; : > /tmp/calls
printf 'input type:keyboard {\n    xkb_layout "br,us"\n    xkb_variant ","\n    xkb_options "grp:alt_shift_toggle,lv3:ralt_switch"\n}\n' > "$input"
eval "$(dbus-daemon --session --fork --print-address=1 --print-pid=3 3>/tmp/dbus.pid | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
# O -d põe no log cada opção que o Sway recebe
sway -d -c "$HOME/.config/sway/config" > /tmp/sway.log 2>&1 &
sway_pid=$!
trap 'kill $sway_pid 2>/dev/null; kill "$(cat /tmp/dbus.pid 2>/dev/null)" 2>/dev/null' EXIT
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock)
export G_DEBUG=fatal-criticals
# Um teclado o tempo todo: sem ele, o campo perderia o foco entre uma tecla e outra
wtype -s 3600000 -k F24 & keyboard=$!
trap 'kill $keyboard $sway_pid 2>/dev/null; kill "$(cat /tmp/dbus.pid 2>/dev/null)" 2>/dev/null' EXIT

pointer() { swaydesk-vpointer --size 1280x1000 "$@"; }
title() { swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n):
    if n.get("app_id") == sys.argv[1]:
        print(n.get("name") or "")
    for c in n.get("nodes", []) + n.get("floating_nodes", []):
        walk(c)
walk(json.load(sys.stdin))' "$app_id"; }
title_is() { [ "$(title)" = "$1" ]; }
has() { grep -qxF -- "$2" "$1"; }
lacks() { ! grep -q -- "$2" "$1"; }
shot() { grim "/out/windows-$1.png" 2>/dev/null; }

"$bin" --panel sway > /tmp/app.log 2>&1 &
app=$!
wait_for title_is "Windows — Settings" && ok "--panel sway abre o Janelas" || fail "o título: $(title)"
sleep 1.5
shot 1-open

# Em tela cheia: os espaçamentos mudam durante o teste, e a janela não sai do lugar
INNER_PLUS="1113 374" OUTER_RESTORE="989 433" OUTER_PLUS="1113 433" OUTER_TEXT="1035 433" DELAY_TEXT="920 671" SYSTEM="934 94"
# As listas abertas têm o primeiro item 49 pixels abaixo do botão, e os outros de 35 em 35
TILING_LIST="1093 86" MAIN_STACK="1077 205" MODIFIER_LIST="1092 756" ALT="1077 840" CAPS_LIST="962 490" ESC="950 609" CTRL="985 574"
FLOATING_LIST="976 270" LINE="976 319" DELAY_PLUS="996 671" NATURAL="989 168"
click() { pointer move $1 $2 sleep 100 click sleep 200; }
# typed CAMPO ANTES DEPOIS: digita em duas partes, e um arquivo do config.d muda no meio
typed() {
  click $1; wtype -M ctrl a -m ctrl "$2" -s 1500 "$3" -k Return & local keys=$!
  sleep 0.6; echo '# nada' > "$conf/50-other.conf"; wait $keys; rm "$conf/50-other.conf"
}
# held_twice BOTÃO: dois cliques com a gravação do primeiro ainda à espera da trava, e um arquivo do config.d muda no meio
held_twice() {
  flock "$XDG_RUNTIME_DIR/sway-tweaks.lock" sleep 3 & local holder=$!
  sleep 0.2; click $1; sleep 0.8; echo '# nada' > "$conf/50-other.conf"; sleep 0.8; click $1; wait $holder; rm "$conf/50-other.conf"
}
outer_edge() { swaymsg -t get_workspaces | python3 -c 'import json, sys; print(json.load(sys.stdin)[0]["rect"]["x"])'; }
edge_is() { [ "$(outer_edge)" = "$1" ]; }

# 1. Uma mudança: só a linha dela entra, e as outras ficam como estavam
click $INNER_PLUS; click $INNER_PLUS; click $INNER_PLUS
wait_for has "$shared" "gaps inner 8" && ok "o espaçamento de dentro grava a linha dele" || fail "sem gaps inner 8: $(cat "$shared")"
if has "$shared" "# minha linha" && has "$shared" "mouse_warping   container" && has "$shared" "gaps outer 9"; then
  ok "as outras linhas ficam"; else fail "as outras linhas: $(cat "$shared")"; fi
[ "$(grep -c 'gaps inner' "$shared")" = 1 ] && ok "uma linha só do ajuste" || fail "repetida: $(cat "$shared")"
[ -z "$(find "$conf" -name '.*')" ] && ok "nenhum temporário fica" || fail "sobrou: $(ls -A "$conf")"

# 2. O Restaurar: a linha sai, e a sessão volta aos 5 do config
edge=$(outer_edge)
sleep 1; click $OUTER_RESTORE
wait_for lacks "$shared" "gaps outer" && ok "o Restaurar tira a linha" || fail "a linha ficou: $(cat "$shared")"
wait_for edge_is $((edge - 4)) && ok "e a sessão muda na hora ($edge → $((edge - 4)))" || fail "a beirada: $edge → $(outer_edge)"
shot 2-restored
# Uma área com o espaçamento dela no config, e uma janela escondida no scratchpad, que não está em área nenhuma
cat > /tmp/window.py <<'PY'
import sys, gi
gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk
GLib.set_prgname(sys.argv[1])
app = Gtk.Application(application_id=sys.argv[1])
app.connect("activate", lambda a: Gtk.ApplicationWindow(application=a, title=sys.argv[1]).present())
app.run()
PY
in_tree() { swaymsg -t get_tree | grep -q "\"app_id\": \"$1\""; }
swaymsg 'workspace "3: a.b"' > /dev/null
python3 /tmp/window.py test.Hidden > /tmp/window.log 2>&1 & hidden=$!
wait_for in_tree test.Hidden || fail "a janela do scratchpad não abriu: $(cat /tmp/window.log)"
swaymsg '[app_id="test.Hidden"] move scratchpad' > /dev/null
python3 /tmp/window.py test.Own >> /tmp/window.log 2>&1 & own=$!
wait_for in_tree test.Own || fail "a janela da área não abriu: $(cat /tmp/window.log)"
swaymsg 'workspace 1' > /dev/null; sleep 1
edges() { swaymsg -t get_workspaces | python3 -c 'import json, sys; print(*(w["rect"]["x"] for w in sorted(json.load(sys.stdin), key=lambda w: w["name"])))'; }
edges_are() { [ "$(edges)" = "$1" ]; }

# 3. O que o Sway Tweaks grava aparece com a página aberta: o mais um parte do valor dele
sed -i 's/^gaps inner 8/gaps inner 30/' "$shared"; sleep 1.5
click $INNER_PLUS
wait_for has "$shared" "gaps inner 31" && ok "o valor gravado por fora aparece com a página aberta" || fail "não partiu do 30: $(cat "$shared")"

# 3b. Um número digitado aos poucos, e um valor que ainda não foi gravado, ficam quando o painel é lido de novo no meio
typed "$OUTER_TEXT" 1 2; shot 3-typed
wait_for has "$shared" "gaps outer 12" && ok "um número digitado aos poucos é gravado inteiro" || fail "digitou 12: $(cat "$shared")"
sleep 1; held_twice "$OUTER_PLUS"
wait_for has "$shared" "gaps outer 14" && ok "o segundo clique parte do primeiro, que ainda não foi gravado" || fail "não foi a 14: $(cat "$shared")"
sleep 1; click $OUTER_RESTORE; wait_for lacks "$shared" "gaps outer" || fail "o Restaurar depois de digitar: $(cat "$shared")"; sleep 1

# 4. O 99-local.conf vence: o controle fica travado
printf '\ngaps inner 21\n' > "$conf/99-local.conf"; sleep 1.5
shot 3-locked
before=$(cat "$shared"); click $INNER_PLUS; sleep 2
[ "$(cat "$shared")" = "$before" ] && ok "um valor do 99-local.conf trava o controle" || fail "mudou travado: $(cat "$shared")"
rm "$conf/99-local.conf"; sleep 1.5

# 5. O outro app com a trava: nada é gravado, e o controle volta ao que vale
flock "$XDG_RUNTIME_DIR/sway-tweaks.lock" sleep 8 &
sleep 0.5; click $INNER_PLUS; sleep 6.5
shot 4-busy
has "$shared" "gaps inner 31" && ok "com a trava na mão do outro app, nada é gravado" || fail "gravou sem a trava: $(cat "$shared")"
wait $!; sleep 0.5; click $INNER_PLUS
wait_for has "$shared" "gaps inner 32" && ok "solta a trava, a mudança seguinte entra" || fail "depois da trava: $(cat "$shared")"

# 6. Uma linha que este Sway não aceita (de outra versão, ou do SwayFX) fica, e não impede as mudanças
echo 'bogus_command 1' >> "$shared"; sleep 1.5
click $INNER_PLUS
wait_for has "$shared" "gaps inner 33" && has "$shared" "bogus_command 1" && ok "uma linha que o Sway já recusava não impede a mudança" || fail "recusou: $(cat "$shared")"
wait_for edges_are "38 25" && ok "o espaçamento novo na área em uso, e o dela na que tem um próprio" || fail "beiradas: $(edges)"
kill -0 "$sway_pid" && ok "o Sway segue de pé com uma janela no scratchpad" || fail "o Sway caiu: $(tail -5 /tmp/sway.log)"
kill "$hidden" "$own"
sleep 1.5; shot 5-kept
[ -z "$(find "$conf" -name '.*')" ] && ok "nem deixa um temporário" || fail "sobrou: $(ls -A "$conf")"
sed -i '/bogus_command/d' "$shared"; sleep 1

# 7. As listas: a tecla do mouse, com os botões como estavam, e a organização automática, que vai para o config.toml
click $MODIFIER_LIST; sleep 0.5; shot 6-list; click $ALT
wait_for has "$shared" "floating_modifier Mod1 normal" && ok "a tecla do mouse grava o Alt" || fail "a tecla: $(cat "$shared")"
# De "sem borda" para a linha: com a espessura do Sway, e não com zero
click $FLOATING_LIST; sleep 0.5; click $LINE
wait_for has "$shared" "default_floating_border pixel 2" && ok "de sem borda para a linha, com uma espessura que se vê" || fail "a borda: $(cat "$shared")"
click $TILING_LIST; sleep 0.5; click $MAIN_STACK
wait_for has "$HOME/.config/swaydesk/config.toml" 'auto_tiling = "main-stack"' && ok "a organização automática vai para o config.toml" \
  || fail "config.toml: $(cat "$HOME/.config/swaydesk/config.toml")"
wait_for has /tmp/calls "autotiling apply" && ok "e o programa dela é chamado pelo Sway" || fail "chamadas: $(cat /tmp/calls)"

sleep 1; shot 6-tiling-program-missing

# 8. O teclado: a lista de opções muda no arquivo em que já está, com a que o app não conhece. Fora dele, um Sway Tweaks
# antes do 0.2.1, já aberto, a apagaria
"$bin" --panel keyboard; wait_for title_is "Keyboard — Settings" || fail "o título: $(title)"
sleep 1.5; click $CAPS_LIST; sleep 0.5; shot 7-caps; click $ESC
wait_for grep -q 'xkb_options "grp:alt_shift_toggle,lv3:ralt_switch,caps:escape"' "$input" && ok "o Caps Lock muda a lista no 80-input.conf, onde ela estava" \
  || fail "sem a lista: $(cat "$input")"
lacks "$shared" xkb_options && ok "e ela não vai para o arquivo dividido" || fail "foi: $(cat "$shared")"
grep -q 'xkb_layout "br,us"' "$input" && has "$shared" "gaps inner 33" && ok "os layouts e as outras linhas ficam" \
  || fail "perdeu algo: $(cat "$input" "$shared")"
sleep 1.5; shot 8-caps-chosen
typed "$DELAY_TEXT" 5 50; shot 8-typed
wait_for grep -q 'repeat_delay 550' "$input" && ok "o atraso digitado aos poucos é gravado inteiro" || fail "digitou 550: $(cat "$input")"
sleep 1; held_twice "$DELAY_PLUS"
wait_for grep -q 'repeat_delay 650' "$input" && ok "e o segundo clique parte do primeiro também aqui" || fail "não foi a 650: $(cat "$input")"
sed -i '/repeat_delay/d' "$input"; sleep 1.5
swaymsg reload && sway -C -c "$HOME/.config/sway/config" > /tmp/check.log 2>&1 && ok "o Sway aceita o config inteiro no fim" \
  || fail "o Sway recusou: $(cat /tmp/check.log)"
kill -0 "$app" 2>/dev/null && ok "a Central segue aberta, sem erro do GTK" || fail "a Central caiu: $(cat /tmp/app.log)"
if grep -qE 'CRITICAL|WARNING|panicked' /tmp/app.log; then fail "avisos no log: $(grep -E 'CRITICAL|WARNING|panicked' /tmp/app.log)"; fi

# 9. O que foi escolhido logo antes de fechar a janela também é gravado, e um número não volta atrás no meio dos cliques
# Sem lista no 80-input.conf, ela vai para o arquivo dividido com o Sway Tweaks
sed -i '/xkb_options/d' "$input"; sleep 1.5
click 990 490; sleep 0.5; shot 9-caps-again; click $CTRL
pointer move $DELAY_PLUS click sleep 250 click
swaymsg "[app_id=\"$app_id\"] kill" > /dev/null
gone() { ! kill -0 "$app" 2>/dev/null; }
wait_for gone && ok "a Central fecha" || fail "a Central segue aberta"
has "$shared" 'input type:keyboard xkb_options "ctrl:nocaps"' \
  && ok "a tecla escolhida antes de fechar é gravada" || fail "perdeu a tecla: $(cat "$shared")"
grep -q 'repeat_delay 700' "$input" && ok "e os dois passos do atraso" || fail "perdeu o atraso: $(cat "$input")"
leftovers=$(find "$conf" "$XDG_RUNTIME_DIR" -name '.*.new*' -o -name '.swaydesk-settings-check-*')
[ -z "$leftovers" ] && ok "nada fica pela metade" || fail "sobrou: $leftovers"

# 10. Reaberta enquanto a mudança de antes de fechar ainda espera a trava: uma janela nova, que fica
"$bin" --panel keyboard >> /tmp/app.log 2>&1 &
app=$!
wait_for title_is "Keyboard — Settings" || fail "a Central não reabriu: $(title)"
sleep 1.5
flock "$XDG_RUNTIME_DIR/sway-tweaks.lock" sleep 3 & holder=$!
sleep 0.2; click $DELAY_PLUS
swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; sleep 0.8
"$bin" --panel windows >> /tmp/app.log 2>&1 &
wait_for title_is "Windows — Settings" && ok "reaberta durante a gravação, a janela aparece" || fail "reaberta: '$(title)'"
wait $holder; wait_for grep -q 'repeat_delay 750' "$input" && ok "a mudança de antes é gravada" || fail "sem ela: $(cat "$input")"
sleep 1; title_is "Windows — Settings" && ok "e a janela fica" || fail "a janela sumiu"

# O mesmo no Mouse, que nenhum arquivo avisa: reaberto antes da gravação, ele mostra o que foi gravado
"$bin" --panel mouse & wait_for title_is "Mouse and touchpad — Settings"; sleep 1; shot 10-mouse
flock "$XDG_RUNTIME_DIR/sway-tweaks.lock" sleep 3 & holder=$!
sleep 0.2; click $NATURAL
swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; sleep 0.8
"$bin" --panel mouse >> /tmp/app.log 2>&1 &
wait $holder
wait_for grep -q 'natural_scroll enabled' "$input" && ok "a rolagem natural é gravada" || fail "sem ela: $(cat "$input")"
sleep 1.5; shot 11-mouse-reopened; click $NATURAL
wait_for grep -q 'natural_scroll disabled' "$input" && ok "e a chave estava ligada: um clique a desliga" || fail "a chave mostrava o valor velho: $(cat "$input")"
swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; wait_for gone && ok "e fecha depois" || fail "a Central segue aberta"

# 11. As opções da pessoa noutro lugar do config: a escolha nova entra na lista dela, e uma linha que não se lê não vira
# uma lista vazia. Os layouts ficam no 80-input.conf, e os controles no lugar de antes
main=$HOME/.config/sway/config; cp "$main" /tmp/main
LIST='grp:alt_shift_toggle,lv3:ralt_switch'
own_options() {  # own_options NOME ARQUIVO TEXTO: escolhe o Esc para o Caps Lock
  rm -f "$conf"/*.conf "$HOME/.config/sway/keyboard.conf"; cp /tmp/main "$main"
  printf 'input type:keyboard {\n    xkb_layout "br,us"\n    xkb_variant ","\n}\n' > "$input"
  printf '%s\n' "$3" > "$HOME/.config/sway/$2"
  [ "$2" = keyboard.conf ] && sed -i 's|^include|include keyboard.conf\ninclude|' "$main"
  "$bin" --panel keyboard >> /tmp/app.log 2>&1 & app=$!
  wait_for title_is "Keyboard — Settings" || fail "$1: a Central não abriu"
  sleep 1.5; click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot "12-$1"
  swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; wait_for gone || fail "$1: a Central segue aberta"
}
kept() { has "$shared" "input type:keyboard xkb_options \"$LIST,caps:escape\"" && ok "as opções da pessoa ficam ($1)" || fail "$1: $(cat "$shared" "$input" 2>&1)"; }
own_options included keyboard.conf "input type:keyboard xkb_options $LIST"; kept "num arquivo incluído"
own_options variable config.d/10-mine.conf "set \$kbd $LIST
input type:keyboard xkb_options \$kbd"; kept "numa variável"
own_options space config.d/10-mine.conf 'input type:keyboard xkb_options "grp:alt_shift_toggle, lv3:ralt_switch"'; kept "com espaços"
own_options plain config.d/10-mine.conf "input type:keyboard xkb_options $LIST"; kept "numa linha comum"
own_options unread config.d/10-mine.conf 'input type:keyboard xkb_options $missing'
! grep -qs xkb_options "$shared" "$input" && ok "uma linha que não se lê não é trocada por uma lista vazia" || fail "gravou: $(cat "$shared" "$input" 2>&1)"
# Um 80-input.conf que não é texto não é um arquivo vazio
own_options binary config.d/10-mine.conf ''
printf 'input type:keyboard {\n    xkb_layout "br"\n}\n# \377\n' > "$input"; cp "$input" /tmp/binary
"$bin" --panel mouse >> /tmp/app.log 2>&1 & app=$!
wait_for title_is "Mouse and touchpad — Settings"; sleep 1.5; click $NATURAL; sleep 2; shot 13-binary
cmp -s "$input" /tmp/binary && ok "um 80-input.conf que não se lê fica como estava" || fail "trocou: $(cat "$input")"
swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; wait_for gone

# 12. Um config que não lê os dois arquivos. As opções travam se ele não lê o 80-input.conf, ou se deixa de fora um
# 40-sway-tweaks.conf que fala delas: nada delas é gravado nem mandado ao Sway, e o resto do painel segue
got() { sed 's/\x1b\[[0-9;]*m//g' /tmp/sway.log | tail -n +"$marked" | grep -q -- "$1"; }
mark() { marked=$(($(wc -l < /tmp/sway.log) + 1)); }
only() {  # only INCLUDE LINHAS-NO-FIM [DIVIDIDO]: abre o Teclado com um config que só lê isto do config.d
  rm -f "$conf"/*.conf; { grep -v '^include' /tmp/main; [ -z "$1" ] || echo "include ~/.config/sway/config.d/$1"; printf '%s' "$2"; } > "$main"
  printf 'input type:keyboard {\n    xkb_layout "br,us"\n    xkb_variant ","\n    xkb_options "%s"\n}\n' "$LIST" > "$input"
  [ -z "${3:-}" ] || printf '%s\n' "$3" > "$shared"
  mark; "$bin" --panel keyboard >> /tmp/app.log 2>&1 & app=$!
  wait_for title_is "Keyboard — Settings" || fail "só o $1: a Central não abriu"; sleep 1.5
}
close() { swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; wait_for gone || fail "a Central segue aberta"; }
delay_is_sent() {  # delay_is_sent CASO
  click $DELAY_PLUS; sleep 2
  got "repeat_delay.*650" && ok "$1: o atraso novo chega ao Sway" || fail "$1: o Sway não recebeu o atraso"
}
MENU='input type:keyboard xkb_options "lv3:ralt_switch,compose:menu"'
locked() {  # locked CASO INCLUDE [DIVIDIDO]
  only "$2" "" "${3:-}"; click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot "14-$1"
  has "$input" "    xkb_options \"$LIST\"" && [ "$(cat "$shared" 2>/dev/null)" = "${3:-}" ] && ok "$1: as opções ficam nos dois arquivos" || fail "$1: $(cat "$input" "$shared" 2>&1)"
  got "set-xkb_options" && fail "$1: o Sway recebeu opções" || ok "$1: e o Sway não recebe nenhuma"
  delay_is_sent "$1"
  [ "$(cat "$shared" 2>/dev/null)" = "${3:-}" ] && has "$input" "    xkb_options \"$LIST\"" && ok "$1: e o atraso não mexe nelas" || fail "$1: o atraso mexeu: $(cat "$input" "$shared" 2>&1)"
}
locked only-40 40-sway-tweaks.conf; close
locked neither "" "$MENU"
# O teclado do sistema também não tira as de um arquivo que o config não lê
click $SYSTEM; sleep 2
! grep -q xkb_layout "$input" && has "$shared" "$MENU" && ok "o teclado do sistema tira só os layouts" || fail "o teclado do sistema: $(cat "$input" "$shared")"
close
locked only-80 80-input.conf "$MENU"; close
# Nem com uma linha que não se lê no próprio config
only 80-input.conf 'include "$(echo ~/.config/sway/none.conf)"
' "$MENU"; click $SYSTEM; sleep 2
! grep -q xkb_layout "$input" && has "$shared" "$MENU" && ok "nem com uma linha que não se lê no config" || fail "a linha que não se lê: $(cat "$input" "$shared")"
close
locked only-80-doubt 80-input.conf 'include "$(echo x.conf)"'; close
# Um config principal que não se consegue ler trava as opções e diz que arquivo é (a captura), sem a dica do include
only '*' ""; swaymsg "[app_id=\"$app_id\"] kill" > /dev/null; wait_for gone; chmod 000 "$main"
"$bin" --panel keyboard >> /tmp/app.log 2>&1 & app=$!
wait_for title_is "Keyboard — Settings" || fail "sem ler o config: a Central não abriu"; sleep 1.5
click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot 14-main-unreadable
has "$input" "    xkb_options \"$LIST\"" && [ ! -e "$shared" ] && ok "sem ler o config, as opções ficam" || fail "sem ler o config: $(cat "$input" "$shared" 2>&1)"
close; chmod 644 "$main"
# Quem seguiu a dica da 0.2.5, que só pedia o 80-input.conf, segue mudando as opções
for text in "" "gaps inner 8"; do
  only 80-input.conf "" "$text"; click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot 14-only-80-free
  has "$input" "    xkb_options \"$LIST,caps:escape\"" && lacks "$input" 'xkb_options "caps:escape"' && ok "só o 80-input.conf ($text): as opções da pessoa ficam" || fail "só o 80-input.conf ($text): $(cat "$input" "$shared" 2>&1)"
  got "set-xkb_options for config: type:keyboard options: $LIST,caps:escape" && ok "só o 80-input.conf ($text): e o Sway as recebe" || fail "só o 80-input.conf ($text): o Sway não recebeu as opções"
  delay_is_sent "só o 80-input.conf ($text)"; close
done
# A linha da 0.2.5 e a nova, as duas: o dividido é lido por último e vence. A escolha entra na lista dele, e a outra fica
only 80-input.conf 'include ~/.config/sway/config.d/*
' "$MENU"; click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot 14-both-includes
has "$shared" 'input type:keyboard xkb_options "lv3:ralt_switch,compose:menu,caps:escape"' && has "$input" "    xkb_options \"$LIST\"" \
  && ok "com os dois includes, muda a lista que vence" || fail "com os dois includes: $(cat "$input" "$shared")"
got "set-xkb_options for config: type:keyboard options: lv3:ralt_switch,compose:menu,caps:escape" && ok "e o Sway a recebe" || fail "o Sway não recebeu a lista que vence"
close
# Uma linha lida depois dos dois, ou uma lista só dele em cada teclado ligado: a escolha não valeria, e nada é gravado
beaten() {  # beaten CASO LINHA
  only '*' "$2
"; click $CAPS_LIST; sleep 0.5; click $ESC; sleep 2; shot "14-$1"
  has "$input" "    xkb_options \"$LIST\"" && [ ! -e "$shared" ] && ! got "set-xkb_options" && ok "$1: a lista não muda" || fail "$1: $(cat "$input" "$shared" 2>&1)"
  delay_is_sent "$1"; close
}
beaten later-options "$MENU"
keyboards=$(swaymsg -r -t get_inputs | python3 -c 'import json, sys; [print(d["identifier"]) for d in json.load(sys.stdin) if d["type"] == "keyboard"]')
beaten own-options "$(printf '%s\n' "$keyboards" | sed 's/.*/input "&" xkb_options compose:menu/')"
# Um 80-input.conf só de leitura que não tem o que tirar não impede o teclado do sistema de tirar as opções do outro
only '*' "" "$MENU"; close; printf 'input type:pointer {\n    natural_scroll enabled\n}\n' > "$input"; chmod 444 "$input"
"$bin" --panel keyboard >> /tmp/app.log 2>&1 & app=$!
wait_for title_is "Keyboard — Settings"; sleep 1.5; click $SYSTEM; sleep 2; shot 14-read-only-system
lacks "$shared" xkb_options && ok "o teclado do sistema não grava o que não muda" || fail "o teclado do sistema: $(cat "$shared")"
close; chmod 644 "$input"
# Um 80-input.conf só de leitura, com linhas da pessoa: nada é trocado
only '*' ""; printf '# minha\n' >> "$input"; chmod 444 "$input"; before=$(cat "$input"); sleep 1; click $DELAY_PLUS; sleep 2; shot 14-read-only
[ "$(cat "$input")" = "$before" ] && ok "um arquivo só de leitura fica como está" || fail "o só de leitura mudou: $(cat "$input")"
close; chmod 644 "$input"
# Uma linha do próprio config, depois do include, vence: o painel diz qual é (a captura)
only '*' 'input type:keyboard repeat_delay 300
'; shot 15-later-line; close
# Com as opções travadas, o teclado do sistema não manda uma lista vazia à sessão
only '*' 'include "$(echo ~/.config/sway/none.conf)"
'; mark; click $SYSTEM; sleep 2; shot 16-system
! grep -q xkb_layout "$input" && ok "o teclado do sistema tira os layouts" || fail "os layouts ficaram: $(cat "$input")"
got "set-xkb_layout" && ! got "set-xkb_options" && ok "e as opções que não se leram ficam na sessão" || fail "o Sway recebeu as opções"
close
exit $failed
