#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# O swaydesk-click-catcher num Sway headless com duas telas. Roda dentro do contêiner swaydesk-smoke:debian13, com o
# repositório em /repo e o binário em /bin:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-click-catcher:/bin/swaydesk-click-catcher:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-click-catcher.sh
#
# Sem ponteiro no headless, o clique fica para a VM; aqui, a vida do catcher: com um processo que já terminou, sai na
# hora; com um vivo, uma camada mapeada por tela; quando o processo termina, sai logo. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8 GTK_A11Y=none
printf 'output HEADLESS-1 resolution 1280x720\noutput HEADLESS-2 resolution 1280x720\noutput * bg #c8c8c8 solid_color\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1
failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
catcher=/bin/swaydesk-click-catcher

# Um processo que já terminou: sai na hora, com 0
sleep 0 & gone=$!; wait "$gone"
if timeout 5 "$catcher" --pid "$gone"; then ok "processo já terminado: sai com 0"; else fail "processo já terminado: não saiu com 0"; fi
# Uso errado: 2
timeout 5 "$catcher" > /dev/null 2>&1; [ $? = 2 ] && ok "sem --pid: sai com 2" || fail "sem --pid não deu 2"

# Um processo vivo: uma camada por tela, mapeada; quando ele termina, o catcher sai
sleep 60 & target=$!
SWAYDESK_UI_DEBUG=1 "$catcher" --pid "$target" > /tmp/catcher.log 2>&1 & pid=$!
# As duas camadas avisam do mapa um segundo depois de abrir (SWAYDESK_UI_DEBUG): até 5 s, numa máquina ocupada
for _ in $(seq $ticks); do [ "$(grep -c 'catcher: mapped=' /tmp/catcher.log)" -ge 2 ] && break; sleep 0.1; done
grep -q 'catchers: 2 for 2 monitors' /tmp/catcher.log && ok "duas camadas para as duas telas" || { fail "camadas"; cat /tmp/catcher.log; }
[ "$(grep -c 'catcher: mapped=true' /tmp/catcher.log)" = 2 ] && ok "as duas mapeadas" || { fail "não mapeadas"; cat /tmp/catcher.log; }
kill -0 "$pid" 2>/dev/null && ok "fica enquanto o processo vive" || fail "saiu antes do processo"
kill "$target"
for _ in $(seq $ticks); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$pid" 2>/dev/null; then fail "não saiu 2 s depois do processo"; kill "$pid"; else ok "sai quando o processo termina"; fi
grep -q "CRITICAL\|panicked" /tmp/catcher.log && { fail "avisos no log"; cat /tmp/catcher.log; }

# O fundo: sem --dim a tela fica como está; com ele, escurecida como atrás da grade (rgba(0,0,0,0.45) sobre o cinza 200
# dá 110) nas duas telas, e volta quando o processo termina. O pixel é o último do PPM de 1x1
pixel() { grim -t ppm -g "$1,300 1x1" - | tail -c 3 | od -An -tu1 | awk '{print $1}'; }
near() { [ "$1" -ge "$(($2 - 3))" ] && [ "$1" -le "$(($2 + 3))" ]; }
shade() { # shade <rótulo> <esperado> [opções do catcher]
  label=$1 want=$2; shift 2
  sleep 60 & target=$!
  SWAYDESK_UI_DEBUG=1 "$catcher" "$@" --pid "$target" > /tmp/shade.log 2>&1 & pid=$!
  for _ in $(seq $ticks); do [ "$(grep -c 'catcher: mapped=' /tmp/shade.log)" -ge 2 ] && break; sleep 0.1; done
  left=$(pixel 100) right=$(pixel 1380)
  if near "${left:-0}" "$want" && near "${right:-0}" "$want"; then ok "$label"; else fail "$label: $left e $right, esperado $want"; fi
  kill "$target"; wait "$pid" 2>/dev/null
}
shade "sem --dim a tela não muda" 198
shade "com --dim as duas telas escurecem" 110 --dim
sleep 0.5; after=$(pixel 100)
near "${after:-0}" 200 && ok "o fundo sai com o catcher" || fail "o fundo ficou: $after"
exit $failed
