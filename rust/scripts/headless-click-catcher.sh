#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# O swaydesk-click-catcher num Sway headless com duas telas. Roda dentro do contêiner swaydesk-smoke:debian13, com o
# repositório em /repo e o binário em /bin:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-click-catcher:/bin/swaydesk-click-catcher:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-click-catcher.sh
#
# A vida do catcher: com um processo que já terminou, sai na hora; com um vivo, uma camada mapeada por tela, também numa
# ligada depois e com escala fracionada; quando o processo termina, sai logo. Um clique (com o swaydesk-vpointer) encerra
# o processo, e o botão que já estava apertado, ao ser solto, não. Sai com 1 se algum caso falhar.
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
# As camadas avisam do mapa (SWAYDESK_UI_DEBUG)
for _ in $(seq $ticks); do [ "$(grep -c 'catcher: mapped ' /tmp/catcher.log)" -ge 2 ] && break; sleep 0.1; done
[ "$(grep -c 'catcher: mapped 1280x720' /tmp/catcher.log)" = 2 ] && ok "uma camada do tamanho de cada tela" || { fail "camadas"; cat /tmp/catcher.log; }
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
  for _ in $(seq $ticks); do [ "$(grep -c 'catcher: mapped ' /tmp/shade.log)" -ge 2 ] && break; sleep 0.1; done
  sleep 0.2
  left=$(pixel 100) right=$(pixel 1380)
  if near "${left:-0}" "$want" && near "${right:-0}" "$want"; then ok "$label"; else fail "$label: $left e $right, esperado $want"; fi
  kill "$target"; wait "$pid" 2>/dev/null
}
shade "sem --dim a tela não muda" 200
shade "com --dim as duas telas escurecem" 110 --dim
sleep 0.5; after=$(pixel 100)
near "${after:-0}" 200 && ok "o fundo sai com o catcher" || fail "o fundo ficou: $after"

# O clique: o de fora encerra o processo (o lançador); o botão apertado antes, solto sobre a camada, não
export SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
swaydesk-vpointer --size 2560x720 sleep 3600000 & keeper=$!
P() { swaydesk-vpointer --size 2560x720 "$@"; }
mapped() { for _ in $(seq $ticks); do [ "$(grep -c 'catcher: mapped ' /tmp/click.log)" -ge "$1" ] && return 0; sleep 0.1; done; return 1; }
begin() { sleep infinity & target=$!; SWAYDESK_UI_DEBUG=1 "$catcher" "$@" --pid "$target" > /tmp/click.log 2>&1 & pid=$!; }
ended() { for _ in $(seq $ticks); do kill -0 "$1" 2>/dev/null || return 0; sleep 0.1; done; return 1; }
P move 600 300; begin --dim; mapped 2; sleep 0.3
P move 600 300 click; ended "$target" && ended "$pid" && ok "um clique fora encerra o processo e o catcher" || fail "o clique não encerrou"
P move 1900 300; begin --dim; mapped 2; sleep 0.3
P click right; ended "$target" && ok "na outra tela também, sem mexer o ponteiro" || fail "o clique na outra tela não encerrou"
P move 600 300 press sleep 1500 release & holding=$!; sleep 0.8; begin --dim; mapped 2; wait "$holding"; sleep 0.5
kill -0 "$target" 2>/dev/null && ok "o botão apertado antes, ao ser solto, não o encerra" || fail "soltar o botão encerrou o processo"
# Uma tela tirada e religada com ele aberto, e a escala fracionada
swaymsg -q output HEADLESS-2 disable; sleep 0.5
kill -0 "$pid" 2>/dev/null && near "$(pixel 100)" 110 && ok "tirar uma tela não o derruba" || fail "caiu ao tirar uma tela"
swaymsg -q output HEADLESS-2 enable scale 1.5; mapped 3; sleep 0.5
swaymsg -q 'output * bg #c8c8c8 solid_color'; sleep 1 # o swaybg de antes saiu com a tela
grep -q 'catcher: mapped 853x480' /tmp/click.log && ok "a tela religada ganha a camada, com escala 1,5" || { fail "sem camada na tela religada"; cat /tmp/click.log; }
dim1=$(pixel 1380) dim2=$(pixel 2100)
# Morto de fora, não fica nada; e o fim do processo por um sinal também o encerra
kill -KILL "$target"; wait "$target" 2>/dev/null; ended "$pid" && ok "o processo morto o encerra" || fail "ficou depois do processo morto"
sleep 0.3; near "$(pixel 100)" 200 && ok "e a tela volta" || fail "a tela ficou escura"
# O fundo do teste sai em degradê com essa escala (é um pixel esticado): cada ponto contra ele mesmo sem o catcher
near "$dim1" $(($(pixel 1380) * 55 / 100)) && near "$dim2" $(($(pixel 2100) * 55 / 100)) \
  && ok "a tela religada estava toda escurecida" || fail "a religada: $dim1 e $dim2, sem o catcher $(pixel 1380) e $(pixel 2100)"
kill "$keeper"
exit $failed
