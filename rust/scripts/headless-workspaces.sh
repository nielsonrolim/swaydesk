#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: um
# Sway ou uma janela esquecida confunde a sua sessão.
# As áreas por monitor (swaydesk-workspaces) num Sway headless de verdade, com duas saídas:
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces.sh
#
# As saídas do Sway headless têm todas a mesma identidade: aqui elas se distinguem pelo nome, como dois monitores iguais.
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh

$ws daemon 2>/tmp/ws.log &
sleep 2
want "at login each output starts in its own area 1" "11:1@2: 1@1:" "$(state)"
want "the bar is opened again with the areas" "restart" "$(cat /tmp/ws-bar)"
want "without a notification server, nothing is sent" "status org.freedesktop.Notifications 0" "$(cat /tmp/ws-busctl) $(wc -l </tmp/ws-notices)"

m focus output HEADLESS-1; $ws go 3; win a1
m focus output HEADLESS-2; $ws go 3; win b1; win b2
$ws go 4; win t1; win t2; m layout tabbed
want "the same key goes to the area of the output in use" "13:3@2:b1,b2 14:4@2:t1,t2 3@1:a1" "$(state)"
$ws go prev
want "prev stays on the output" "13:3* 3" "$(seen)"
m '[app_id=t2] focus'; $ws move 5
want "a window moves inside its output" "13:3@2:b1,b2 14:4@2:t1 15:5@2:t2 3@1:a1" "$(state)"
$ws go 5; $ws move --follow 4
want "with --follow the focus goes along" "14:4* 3" "$(seen)"

# O cabo
m output HEADLESS-2 disable; settle
want "without the cable the windows join the equivalent areas" "3@1:a1,b1,b2 4@1:t1,t2" "$(state)"
want "the area in view is the same one" "4*" "$(seen)"
m '[app_id=b2] move container to workspace 6'; m workspace 3; win n1
m output HEADLESS-2 enable; settle
want "back, only what we moved returns" "13:3@2:b1 14:4@2:t1,t2 3@1:a1,n1 6@1:b2" "$(state)"
want "and the output shows what it showed" "14:4 3*" "$(seen)"
want "without opening the bar again" "1" "$(bars)"
# A barra reaberta por outro motivo com uma tela só não tem as áreas da outra
m output HEADLESS-2 disable; settle; /tmp/ws-bin/bar other
m output HEADLESS-2 enable; settle
want "a bar opened meanwhile is opened again" "3" "$(bars)"

# Fora e de volta antes da espera (a suspensão, uma troca de modo), sem e com uma janela aberta logo na volta
before=$(state)
m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; settle
want "a short absence changes nothing" "$before" "$(state)"
want "nor what is in view" "14:4 3*" "$(seen)"
# Quem escolhe outra área assim que a tela volta fica nela
m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; sleep 1
m focus output HEADLESS-2; for area in "14:4" "13:3"; do m "workspace \"$area\""; done; settle
want "an area chosen right after it stays in view" "13:3* 3" "$(seen)"
m 'workspace "14:4"'; m focus output HEADLESS-1; sleep 1
m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; m focus output HEADLESS-2; win q1; settle
want "a window opened right after it stays on its output" "@2" "$(state | tr ' ' '\n' | grep q1 | grep -o '@.')"
want "in an area of its output" "" "$(state | tr ' ' '\n' | grep -E '^[0-9]@2:')"
want "and in view" "q1" "$(state | tr ' ' '\n' | grep -F "$(seen | tr ' ' '\n' | grep '\*' | tr -d '*')@2" | grep -o q1)"
m '[app_id=q1] kill'; m focus output HEADLESS-1; m 'workspace "14:4"'; m workspace number 3; sleep 1

# A piscada com o foco na tela que sai, a da primeira tela, e a das duas de uma vez
flap() { # flap NOME SAÍDA
  local before view keys; before=$(state) view=$(seen | tr -d '*') keys=$(onto)
  m output "$2" disable; sleep 1; m output "$2" enable; settle
  want "$1: the windows stay" "$before" "$(state)"
  want "$1: the areas in view too" "$view" "$(seen | tr -d '*')"
  # O teclado não muda de lugar: nem para a tela que voltou, nem para longe dela
  want "$1: the keyboard focus too" "$keys" "$(onto)"
}
m focus output HEADLESS-2; flap "the output in use flickers" HEADLESS-2
m focus output HEADLESS-1; flap "the first output flickers" HEADLESS-1
flap "both flicker" "*"

m output HEADLESS-2 disable, output HEADLESS-1 disable; settle; m output HEADLESS-2 enable, output HEADLESS-1 enable; settle
want "both off for longer: the areas in view" "14:4 3" "$(seen | tr -d '*')"
# Uma releitura do config não mexe em nada: nem na área vazia escolhida logo depois, nem numa tela cheia desfeita
m reload; sleep 1; $ws go 8; settle
want "an empty area chosen right after a reload stays" "14:4 8*" "$(seen)"
m workspace number 3; sleep 1

# A tampa: sai a primeira, com o foco na segunda
m '[app_id=t1] focus'
m output HEADLESS-1 disable; settle
want "without the first output the other one uses the plain names" "3@2:a1,b1,n1 4@2:t1,t2 6@2:b2" "$(state)"
want "and shows what it showed" "4*" "$(seen)"
$ws go 4; win n2
m output HEADLESS-1 enable; settle
want "back, the windows opened meanwhile stay on the second output" "13:3@2:b1 14:4@2:n2,t1,t2 3@1:a1,n1 6@1:b2" "$(state)"

# Desligar só o painel não move nada
before=$(state)
m output HEADLESS-2 power off; sleep 1; m output HEADLESS-2 power on; settle
want "power off and on moves nothing" "$before" "$(state)"
m output HEADLESS-2 position 0 0; m output HEADLESS-1 position 1280 0; settle
want "neither does moving the outputs around" "$before" "$(state)"

# O reload apaga as áreas fixadas: o serviço as fixa de novo
m reload; settle
m focus output HEADLESS-1; m workspace number 17:7; win r1
want "after a reload an area still opens on its output" "17:7@2:r1" "$(state | tr ' ' '\n' | grep r1)"

# Desligar e ligar com a sessão aberta
bars_before=$(bars)
printf '[enabled]\nworkspaces_per_monitor = false\n' >"$conf"; m reload; settle
want "off, no area keeps a prefix" "" "$(state | tr ' ' '\n' | grep -E '^[0-9]+:[0-9]+@')"
want "off, the bar is opened again too" "$((bars_before + 1))" "$(bars)"
want "off, no window is lost" "a1 b1 b2 n1 n2 r1 t1 t2" "$(state | grep -oE '[abnrt][12]' | sort | tr '\n' ' ' | sed 's/ $//')"
: >"$conf"; m reload; settle
want "on again, the second output has its prefix" "0" "$(state | tr ' ' '\n' | grep -cE '^[0-9]@2:')"

# Quem já fixa as áreas no próprio config fica como está
echo 'workspace 4 output HEADLESS-2' >>"$main"; m reload; settle
want "someone who pins workspaces keeps their own" "" "$(state | tr ' ' '\n' | grep -E '^[0-9]+:[0-9]+@')"
want "and the state file says why, for Settings" "1" "$(grep -l '"pinned":true' "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json | wc -l)"

want "the notice that failed at login came later, once" "2" "$(wc -l </tmp/ws-notices)"

# Uma sessão que começa com uma tela só: a segunda chega pela primeira vez, sem janelas
sed -i '$d' "$main"; m reload; settle
kill %2 2>/dev/null; pkill -u "$(id -u)" -f 'swaydesk-workspaces daemon'
for app in a1 b1 b2 t1 t2 n1 n2 r1; do m "[app_id=$app] kill"; done
m output HEADLESS-2 disable; sleep 1; m workspace 4; rm -f "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json
wait_for test -z "$(state | grep -oE '[abnrt][12]')"
$ws daemon 2>>/tmp/ws.log &
sleep 2; /tmp/ws-bin/bar login; bars_before=$(bars)
want "with one output, nothing is renamed" "4*" "$(seen)"
want "and there are no groups for the bar" '"groups":[]' "$(grep -o '"groups":\[[^]]*\]' "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json)"
m output HEADLESS-2 enable; settle
want "a second output that arrives starts in its own area 1" "11:1 4*" "$(seen)"
want "and the bar is opened again" "$((bars_before + 1))" "$(bars)"
m focus output HEADLESS-2; $ws go 2; m focus output HEADLESS-1; flap "an empty output flickers" HEADLESS-2
m focus output HEADLESS-2; flap "an empty output in use flickers" HEADLESS-2
# Logo na volta, antes da espera: cada atalho abre a área da tela em uso
m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; sleep 1
m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; sleep 1; $ws go 3
want "without touching anything, the keys stay on the empty output that flickered" "13:3@2" "$(onto)"; settle
m focus output HEADLESS-2; $ws go 2; sleep 1; m output HEADLESS-2 disable; sleep 0.5; $ws go 5; sleep 0.5; m output HEADLESS-2 enable; settle
want "unless the user went elsewhere meanwhile" "5@1" "$(onto)"
# Nem se abriu uma janela enquanto a tela estava fora, mesmo dentro de um grupo que já existia
m focus output HEADLESS-1; $ws go 4; win g1; m split v; win g2; m layout tabbed
m focus output HEADLESS-2; $ws go 2; sleep 1; m output HEADLESS-2 disable; sleep 0.5; win g3; m output HEADLESS-2 enable; settle
want "or opened a window in a group" "4@1" "$(onto)"
# Nem se foi para a outra tela entre duas quedas
m focus output HEADLESS-2; $ws go 2; sleep 1; m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-2 enable; sleep 1
m focus output HEADLESS-1; sleep 0.5; m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-2 enable; settle
want "or left between two drops" "4@1" "$(onto)"
for app in g1 g2 g3; do m "[app_id=$app] kill"; done; sleep 1
# Com o teclado num menu ou na tela de bloqueio, o Sway não marca nenhuma janela com o foco
if python3 -c 'import gi; gi.require_version("GtkLayerShell", "0.1")' 2>/dev/null; then
  m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; sleep 1
  python3 -c '
import gi
gi.require_version("Gtk", "3.0"); gi.require_version("GtkLayerShell", "0.1")
from gi.repository import Gtk, GtkLayerShell as L
w = Gtk.Window(); L.init_for_window(w); L.set_layer(w, L.Layer.OVERLAY); L.set_keyboard_mode(w, L.KeyboardMode.EXCLUSIVE)
w.set_size_request(50, 50); w.show(); Gtk.main()' 2>/dev/null &
  menu=$!; sleep 2
  want "a menu has the keyboard" "" "$(swaymsg -r -t get_tree | grep '"focused": true')"
  m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-2 enable; settle
  kill $menu; sleep 1
  want "and the output in use flickers: it is still the one in use" "12:2@2" "$(onto)"
else
  echo "SKIP: a menu has the keyboard (2 checks): no gtk-layer-shell in this image"
fi
for first in 1 2; do # as duas caem e voltam uma de cada vez, sem ninguém mexer
  m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; sleep 1
  m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-1 disable; sleep 0.5
  m output HEADLESS-$first enable; sleep 0.5; m output HEADLESS-$((3 - first)) enable; settle
  want "both dropped one by one, $first back first: the keyboard returns too" "12:2@2" "$(onto)"
done
m focus output HEADLESS-2; $ws go 2; sleep 1; m output HEADLESS-1 disable, output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-1 enable; sleep 0.5
$ws go 5; m output HEADLESS-2 enable; settle
want "both dropped, and the user is on the one that came back first" "5@1" "$(onto)"
for key in "1 1 1@1" "1 3 3@1" "2 1 11:1@2" "2 3 13:3@2"; do
  read -r out area there <<<"$key"
  m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; m focus output HEADLESS-$out; sleep 1
  m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; sleep 1; m focus output HEADLESS-$out; $ws go "$area"
  want "area $area on output $out right after a flicker" "$there" "$(onto)"; settle
  want "and it stays in view" "$there" "$(onto)"
done
# Três quedas seguidas, com uma janela aberta no meio: ela fica no monitor em que se abriu
m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; sleep 1
for i in 1 2 3; do m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; sleep 0.3; done; settle
want "three drops in a row: the areas in view" "12:2 4" "$(seen | tr -d '*')"
m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-2 enable; sleep 1; m focus output HEADLESS-2; win q2
m output HEADLESS-2 disable; sleep 0.5; m output HEADLESS-2 enable; settle
want "a window opened between two drops stays on its output" "@2" "$(state | tr ' ' '\n' | grep q2 | grep -o '@.')"
want "in an area of that output" "" "$(state | tr ' ' '\n' | grep -E '^[0-9]@2:')"
m '[app_id=q2] kill'; sleep 1
# A área que ganhou o nome depois de nascer (a do login, a de uma queda), já com janelas, noutra queda
m focus output HEADLESS-1; sleep 1; m output HEADLESS-2 disable; settle; m output HEADLESS-2 enable; settle
m focus output HEADLESS-2; win q3; m focus output HEADLESS-1; sleep 1
flap "a renamed area flickers" HEADLESS-2
m '[app_id=q3] focus'; m move workspace to output HEADLESS-1; sleep 1
m output HEADLESS-2 disable; sleep 1; m output HEADLESS-2 enable; settle
want "an area the user took to the other output stays there" "11:1@1:q3" "$(state | tr ' ' '\n' | grep q3)"
want "with the keyboard" "11:1@1" "$(onto)"
m '[app_id=q3] kill'; sleep 1
m focus output HEADLESS-1; $ws go 4; m focus output HEADLESS-2; $ws go 2; sleep 1
m output HEADLESS-1 disable; sleep 1; m output HEADLESS-2 disable; sleep 1; m output HEADLESS-1 enable; sleep 2; m output HEADLESS-2 enable; settle
want "both back one after the other" "12:2 4" "$(seen | tr -d '*')"
m focus output HEADLESS-2; m output HEADLESS-1 disable; settle
want "an empty area in view changes its name too" "2*" "$(seen)"

# O arranjo e a tela cheia, na ida e na volta: o cabo (sai a segunda) e a tampa (sai a primeira)
m output HEADLESS-1 enable; settle
kill_all() { for app in "$@"; do m "[app_id=$app] kill"; done; wait_for test -z "$(tree)"; sleep 1; }
round() { # round NOME [SAÍDAS]: o arranjo de agora tem de voltar igual depois de cada saída (as duas, uma por vez) sair e voltar
  local before; before=$(tree)
  for out in ${2:-2 1}; do
    m output HEADLESS-$out disable; settle; echo "   without $out: $(tree)"
    m output HEADLESS-$out enable; settle
    want "$1 (output $out gone and back)" "$before" "$(tree)"
  done
}
one() { m focus output HEADLESS-1; $ws go 3; win "$1"; }
two() { m focus output HEADLESS-2; $ws go 3; win "$1"; }
one c1; two d1; win d2; m split v; win d3; m layout tabbed
m '[app_id=c1] fullscreen enable'; m '[app_id=d1] fullscreen enable'
round "a tabbed split beside a window, both full screen"
m '[app_id=d1] fullscreen disable'; m '[app_id=d2] focus, focus parent, fullscreen enable'
round "a full screen split"
kill_all c1 d1 d2 d3
one c1; two d1; win d2; win d3; m layout stacking
round "a workspace that is all one stack"
kill_all c1 d1 d2 d3
one c1; two d1; m split v; win d2; m '[app_id=d1] focus, focus parent, split h'; win d3; m split v; win d4; m layout tabbed
round "only splits"
kill_all c1 d1 d2 d3 d4
one c1; two d1; win s1; m '[app_id=s1] floating enable, sticky enable'; $ws go 4; win d2; $ws go 3
round "a sticky window"
kill_all c1 d1 d2 s1
# Com o foco na tela que sai, e outras áreas nela: a fixa volta com a área, e à vista
m focus output HEADLESS-1; $ws go 1; win c1
m focus output HEADLESS-2; $ws go 7; win d2; $ws go 3; win d1; win s1; m '[app_id=s1] floating enable, sticky enable'; m '[app_id=d1] focus'
round "a sticky window on the output in use"
m focus output HEADLESS-1; $ws go 7; win c2; m '[app_id=c2] fullscreen enable'; $ws go 3; win c3
m '[app_id=d2] fullscreen enable'; m focus output HEADLESS-2; $ws go 3; m '[app_id=d1] focus'
round "a sticky window among areas that join" 2
kill_all c1 c2 c3 d1 d2 s1
# Um grupo em abas na tela em uso, que sai e volta: cada tela mostra o que mostrava
for out in 1 2; do
  m focus output HEADLESS-$((3 - out)); $ws go 1; win m1; $ws go 3; win b1
  m focus output HEADLESS-$out; $ws go 1; win m2; $ws go 3; win a1; win x1; m split v; win y1; m layout tabbed; m '[app_id=a1] focus'; sleep 1
  m output HEADLESS-$out disable; settle; m output HEADLESS-$out enable; settle
  want "a tabbed group on output $out in use: each output shows what it showed" "13:3 3" "$(seen | tr -d '*')"
  kill_all m1 m2 a1 b1 x1 y1
done
one c1; two d1; m split v; win d2; m split h
round "a split with a one-window split inside"
kill_all c1 d1 d2
# Uma flutuante volta ao mesmo lugar da tela dela, e o scratchpad não entra em nada disso
place() { swaymsg -r -t get_tree | python3 -c '
import json, sys
def find(n, o):
    if n.get("app_id") == "f1": print(n["rect"]["x"] - o["rect"]["x"], n["rect"]["y"] - o["rect"]["y"])
    for c in n["nodes"] + n["floating_nodes"]: find(c, n if n["type"] == "output" else o)
find(json.load(sys.stdin), None)'; }
hidden() { swaymsg -r -t get_tree | python3 -c '
import json, sys
print(" ".join(c["app_id"] for o in json.load(sys.stdin)["nodes"] if o["name"] == "__i3" for w in o["nodes"] for c in w["floating_nodes"]))'; }
one c1; two d1; win p1; m '[app_id=p1] move scratchpad'; win f1
m '[app_id=f1] floating enable, move position 300 200'; spot=$(place)
round "a floating window"
want "at the same place" "$spot" "$(place)"
want "the scratchpad is untouched" "p1" "$(hidden)"
kill_all c1 d1 f1; m '[app_id=p1] kill'

two s1; m '[app_id=s1] floating enable, sticky enable'
# Só a tampa: sem mais nada na área, a tela que sai entrega a fixa à outra antes de o serviço saber de onde ela veio
round "a workspace with only a sticky window" 1
kill_all s1

# Três telas: uma área nova abre na dela depois que as outras saíram e voltaram
m create_output; settle
m output HEADLESS-1 disable; settle; m output HEADLESS-1 enable; settle; m output HEADLESS-2 disable; settle
m focus output HEADLESS-3; m 'workspace number 5'; win x1; m 'workspace "25:5"'; win x3
want "with one of three gone, a new area opens on its own screen" "25:5@3=x3  5@1=x1" "$(tree)"
m output HEADLESS-2 enable; settle; m focus output HEADLESS-1; m 'workspace "16:6"'; win x2
want "and with all three back" "16:6@2=x2  25:5@3=x3  5@1=x1" "$(tree)"

echo "--- log"; cat /tmp/ws.log
swaymsg exit >/dev/null 2>&1; sleep 1
want "the service ends with Sway" "" "$(pgrep -u "$(id -u)" -f 'swaydesk-workspaces daemon')"
kill "$sway_pid" 2>/dev/null
echo "failures: $fails"
[ "$fails" -eq 0 ]
