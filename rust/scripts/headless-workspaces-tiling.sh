#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# As áreas por monitor (swaydesk-workspaces) ao lado da organização automática: o swaydesk-main-stack e, se a imagem o tem, o
# autotiling (o "spiral"). Os dois mexem nas janelas enquanto uma saída sai e volta:
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-main-stack:/bin/swaydesk-main-stack:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces-tiling.sh
#
# A ordem das janelas pode mudar numa ausência longa (um limite conhecido): aqui se confere a área e a saída de cada uma, e o teclado.
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh
one=HEADLESS-1 two=HEADLESS-2
go() { m focus output "$1"; $ws go "$2"; }
none() { [ -z "$(tree)" ]; }

rounds() { # rounds NOME: três janelas em cada saída, com cada uma em uso, numa ausência longa e numa curta de cada saída
  local use out before keys
  for use in $one $two; do
    go $one 3; win a1; win a2; win a3; go $two 3; win b1; win b2; win b3; go $two 5; win b4; go $two 3; m focus output $use; sleep 1
    before=$(state) keys=$(onto)
    for out in $two $one; do
      m output $out disable; settle; echo "   without $out: $(tree)"
      want "$1, $use in use, $out leaves: no window is lost" "a1 a2 a3 b1 b2 b3 b4" "$(state | tr ' :,' '\n' | grep -x '[ab][1-4]' | sort | xargs)"
      m output $out enable; settle
      want "$1, $use in use, $out gone and back" "$before" "$(state)"
      want "$1, $use in use, $out gone and back: the keyboard" "$keys" "$(onto)"
      m output $out disable; sleep 1; m output $out enable; settle
      want "$1, $use in use, $out flickers" "$before $keys" "$(state) $(onto)"
    done
    m '[app_id="^[ab][1-4]$"] kill'; wait_for none; sleep 1
  done
}

$ws daemon 2>/tmp/ws.log &
sleep 2
swaydesk-main-stack 2>/tmp/ms.log & tiler=$!
sleep 1; rounds "main-stack"
want "main-stack still runs" yes "$(kill -0 $tiler 2>/dev/null && echo yes)"
kill $tiler; sleep 1
if command -v autotiling >/dev/null; then
  autotiling 2>/tmp/at.log & tiler=$!
  sleep 1; rounds "spiral"
  want "autotiling still runs" yes "$(kill -0 $tiler 2>/dev/null && echo yes)"
  kill $tiler
else
  echo "SKIP: spiral (no autotiling in this image)"
fi

echo "--- log"; cat /tmp/ws.log /tmp/ms.log /tmp/at.log 2>/dev/null
echo "failures: $fails"
swaymsg exit; wait $sway_pid
[ "$fails" = 0 ]
