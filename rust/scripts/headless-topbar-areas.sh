#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Os botões das áreas da barra superior (swaydesk-topbar), com clique e roda de verdade, em duas saídas:
#   docker run --rm --network none --memory 2g -u 64000 -v <repo>:/repo:ro -v <bin>/swaydesk-topbar:/bin/swaydesk-topbar:ro \
#     -v <bin>/swaydesk-vpointer:/bin/swaydesk-vpointer:ro swaydesk-smoke:debian13 /repo/rust/scripts/headless-topbar-areas.sh
# O arquivo dos grupos é escrito aqui, no lugar do serviço das áreas. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
{
  echo 'output HEADLESS-1 resolution 1280x720 position 0 0'
  echo 'output HEADLESS-2 resolution 1280x720 position 1280 0'
  # Fixadas como o serviço faz; a 9 fica solta, para nascer onde o Sway quiser
  for a in 1 2 3 4 5 6 7 8; do printf 'workspace "%s" output HEADLESS-1\nworkspace "1%s:%s" output HEADLESS-2\n' $a $a $a; done
} > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
groups=$XDG_RUNTIME_DIR/swaydesk-workspaces-$(basename "$SWAYSOCK").json
two='{"groups":[{"output":"HEADLESS-1","group":0},{"output":"HEADLESS-2","group":1}]}'
write() { printf '%s' "$1" > "$groups.new" && mv "$groups.new" "$groups"; sleep 0.5; }
write "$two"
failed=0
seen() {  # a área à vista em cada saída, com * na do foco
  swaymsg -r -t get_workspaces | python3 -c '
import json, sys
areas = sorted((w for w in json.load(sys.stdin) if w["visible"]), key=lambda w: w["output"])
print(" ".join(w["name"] + "*" * w["focused"] for w in areas))'
}
is() { [ "$(seen)" = "$1" ]; }
want() {
  wait_for is "$2"
  sleep 0.3 # um comando atrasado ainda a mudaria
  if is "$2"; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$(seen)" "$2"; failed=1; fi
}
# Cada botão tem 32 px: o N da saída S fica em 1280*(S-1) + 32*N - 16
at() { echo $((1280 * ($1 - 1) + 32 * $2 - 16)) 13; }
mouse() { swaydesk-vpointer --size 2560x720 "$@"; }

swaymsg -q 'focus output HEADLESS-2; workspace "11:1"; focus output HEADLESS-1; workspace "1"'
swaydesk-topbar > /tmp/topbar.log 2>&1 &
bar=$!
two_bars() { [ "$(swaymsg -r -t get_workspaces | python3 -c 'import json,sys;print(sum(w["rect"]["y"]==26 for w in json.load(sys.stdin)))')" = 2 ]; }
wait_for two_bars; sleep 1
want "o começo" "1* 11:1"
mouse move $(at 1 3) click
want "um clique abre a área" "3* 11:1"
mouse move $(at 2 1) scroll -1
want "a roda para cima, na outra barra, dá a volta" "3 19:9*"
mouse move $(at 2 1) scroll 1
want "e para baixo volta" "3 11:1*"
mouse move $(at 1 1) scroll 1
want "a roda conta da área à vista naquela barra" "4* 11:1"
mouse move $(at 1 1) scroll 3
want "três dentes seguidos são três áreas" "7* 11:1"
mouse move $(at 1 1) click move $(at 1 6) click
want "dois cliques seguidos ficam na ordem" "6* 11:1"
mouse move $(at 1 3) click scroll 2
want "a roda logo depois de um clique conta dele" "5* 11:1"
mouse move $(at 1 5) click
sleep 0.2 # o comando do clique sai de outra thread; o caso tem de caber no segundo que o pedido dura
swaymsg -q 'workspace "7"'
mouse move $(at 1 5) scroll 1
want "um clique na que já está à vista não prende a roda" "8* 11:1"
mouse move $(at 1 6) click
mouse move $(at 2 9) click
want "uma área nova nasce no monitor da barra" "6 19:9*"
swaymsg -q 'focus output HEADLESS-1'
write '{"groups":[]}'
mouse move $(at 2 9) click
want "sem os grupos também" "6 9*"
mouse move $(at 2 4) click
want "mas uma presa pela pessoa abre no monitor dela" "4* 9"
mouse move $(at 1 1) scroll 5
want "e a roda pula a que está no outro" "1* 9"
if kill -0 $bar 2>/dev/null; then echo "ok      a barra segue no ar"; else echo "FALHOU  a barra caiu"; failed=1; fi
swaymsg -q exit
wait $bar 2>/dev/null
[ $failed = 0 ] || cat /tmp/topbar.log
exit $failed
