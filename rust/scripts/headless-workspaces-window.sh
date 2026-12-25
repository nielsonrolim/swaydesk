#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Com as áreas por monitor (swaydesk-workspaces), a janela que tem o teclado depois de todos os monitores caírem e voltarem, com um ou
# dois. Sem tela ligada o Sway não mostra as áreas, e o serviço não sabe qual janela estava em uso: vale a que o Sway guardou.
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces-window.sh
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh
one=HEADLESS-1 two=HEADLESS-2
go() { m focus output "$1"; $ws go "$2"; }
none() { [ -z "$(tree)" ]; }
clean() { m '[app_id="^(a|b)[1-3]$"] kill'; wait_for none; }
start() { $ws daemon 2>>/tmp/ws.log & sleep 3; }
# O serviço cai sem poder arrumar nada
crash() { pkill -9 -u "$(id -u)" -f "$ws daemon"; sleep 0.3; }
# O programa fecha sozinho: sem tela ligada, o kill do Sway não alcança as janelas
quit() { pkill -u "$(id -u)" -f "ws-win.py $1"; sleep 0.5; }
again() { crash; start; }
use() { m "[app_id=$1] focus"; sleep 0.5; }
# A área, a saída e a janela com o teclado: "13:3@2 b1"
at() {
  echo "$(onto) $(swaymsg -r -t get_tree | python3 -c '
import json, sys
def leaf(n):
    inside = {c["id"]: c for c in n["nodes"] + n["floating_nodes"]}
    first = next(iter(n.get("focus") or []), None)
    return leaf(inside[first]) if first in inside else n.get("app_id") or "-"
print(leaf(json.load(sys.stdin)))')"
}
# Os monitores de $screens caem juntos e voltam depois de $1 s; $2, se houver, roda com eles fora
drop() {
  for o in $screens; do m output "$o" ${off:-disable}; done
  sleep "$1"; ${2:-:}
  for o in $screens; do m output "$o" ${on:-enable}; done
  settle
}

m output $two disable; sleep 1; start
for screens in "$one" "$one $two"; do
  if [ "$screens" = $one ]; then many="one monitor" last=$one area=3@1; else many="two monitors" last=$two area=13:3@2; m output $two enable; settle; fi

  go $last 3; win a1; win a2; win a3; sleep 0.5; drop 1; want "$many: the window in use" "$area a3" "$(at)"
  for away in 1 6 15; do
    use a1; drop $away; want "$many, away for $away s: another window since the last drop" "$area a1" "$(at)"
    # Várias trocas antes da queda: vale a última
    use a3; use a1; use a2; drop $away; want "$many, away for $away s: after several changes" "$area a2" "$(at)"
  done
  off="power off" on="power on"; use a3; drop 6; want "$many, only powered off" "$area a3" "$(at)"; off= on=
  use a1; use a2; drop 3 "quit a3"; want "$many: another window closes meanwhile" "$area a2 no" "$(at) $(has a3 && echo yes || echo no)"
  use a1; drop 3 "quit a1"; want "$many: the window in use closes meanwhile" "$area a2 no" "$(at) $(has a1 && echo yes || echo no)"; clean

  go $last 3; win a1; win a2; m floating enable; drop 1; use a1; drop 3; want "$many: from a floating window to a tiled one" "$area a1" "$(at)"
  use a2; drop 3; want "$many: and back to the floating one" "$area a2" "$(at)"; clean
  go $last 3; win a1; m layout tabbed; win a2; win a3; drop 1; use a1; drop 3; want "$many: a tab" "$area a1" "$(at)"; clean
  go $last 3; win a1; win a2; drop 1; use a1; m fullscreen enable; before=$(tree); drop 3
  want "$many: a full screen window" "$area a1 $before" "$(at) $(tree)"; clean

  go $last 3; win a1; win a2; drop 1
  # Com dois, o serviço que reabre sem nenhuma tela ligada ainda pode trocar a área de tela: fica para a 0.2.4
  if [ "$screens" = $one ]; then
    use a1; drop 3 again; want "$many: the service restarts meanwhile" "$area a1" "$(at)"
    use a2; drop 3; want "$many: and the next drop" "$area a2" "$(at)"
  fi
  if command -v swaylock >/dev/null; then
    use a1; swaylock -c 000000 & lock=$!; sleep 1; drop 3; kill -USR1 $lock; wait $lock; sleep 1
    want "$many: locked meanwhile" "$area a1" "$(at)"
  else echo "SKIP: $many: locked meanwhile (no swaylock)"; fi
  clean
done

# --- O monitor em uso volta por último, com as janelas dele já juntadas às da outra tela
go $two 3; win b1; win b2; go $one 3; win a1; go $two 3; use b2; drop 1; use b1
m output $one disable, output $two disable; sleep 1; m output $one enable; settle; m output $two enable; settle
want "the monitor in use returns late" "13:3@2 b1" "$(at)"; clean

echo "--- log"; cat /tmp/ws.log
echo "failures: $fails"
swaymsg exit; wait $sway_pid
[ "$fails" = 0 ]
