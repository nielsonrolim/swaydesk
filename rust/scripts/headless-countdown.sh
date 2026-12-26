#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# A contagem da confirmação só corre à vista: com as saídas apagadas (o sway-idle, o atalho
# niri), a tela bloqueada por cima ou sem saída nenhuma. Os nomes que a suíte monta: swaydesk-session-menu,
# swaydesk-vpointer.
# Sai com 1 se algum caso falhar. Roda em swaydesk-smoke:debian13:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     $(for c in session-menu vpointer; do
#         echo "-v $PWD/rust/target/debian13/release/swaydesk-$c:/bin/swaydesk-$c:ro"; done) \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-countdown.sh
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-gone.sh

all_off() { swaymsg -q 'output * power off'; }
all_on() { swaymsg -q 'output * power on'; }
# A saída da confirmação some: ela fecha, como o Cancelar (uma confirmação que mudasse de superfície podia ficar sem
# teclado no Sway 1.10), e a próxima abre com o teclado
gone_case() {
  if dead $pid; then ok "$1: a confirmação fecha"; else fail "$1: a confirmação segue aberta"; kill $pid; fi
  wait $pid 2>/dev/null
}
again() {
  "$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2
  check "$1: a próxima abriu" kill -0 $pid
  wtype -k Return; sleep 1.5
  if dead $pid; then ok "$1: a próxima abre com o teclado"; return; fi
  kill $pid; wait $pid 2>/dev/null
  # CONHECIDO, só aqui: no Sway 1.10, depois de todos os monitores terem saído, na primeira vez que o único ligado cai com a
  # confirmação aberta, a próxima pode vir sem o teclado (umas 5 a cada 100 vezes). A que se abre depois dela o recebe
  if [ "${2:-}" = 1 ] && [[ $(swaymsg -v) == *" 1.10"* ]]; then
    "$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2
    check "$1: a seguinte abriu" kill -0 $pid
    wtype -k Return; sleep 1.5
    if dead $pid; then echo "CONHECIDO  $1: a próxima veio sem o teclado (Sway 1.10), e a seguinte com ele"; return; fi
    kill $pid
  fi
  fail "$1: a próxima não recebe o Enter"
  wait $pid 2>/dev/null
}
open_on_1 "$menu" --confirm reboot
swaymsg -q 'output * disable'; sleep 65
gone_case "sem saída"; check "sem saída: nada roda" no_actions
# Sem saída nenhuma não abre, e sai com uma falha que não é a de "não deu para mostrar" (3, com a qual o
# sway-sessionmgr age sem confirmar)
timeout 10 "$menu" --confirm reboot >/tmp/nowhere.log 2>&1; rc=$?
check "aberta sem saída: sai na hora, sem ser o código 3 nem o do tempo" test "$rc" != 3 -a "$rc" != 124
check "aberta sem saída: diz no log" grep -q "no monitor" /tmp/nowhere.log
check "aberta sem saída: nada roda" no_actions
cat /tmp/nowhere.log >>/tmp/app.log
swaymsg -q 'output * enable'; sleep 2
again "sem saída"
# Uma saída só, piscando: fecha, e a próxima funciona, várias vezes; o mesmo com o bloqueio posto enquanto ela está fora
swaymsg -q output HEADLESS-2 disable; sleep 1; : > /tmp/actions
for i in 1 2 3 4 5; do
  "$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2
  swaymsg -q output HEADLESS-1 disable; sleep 2; swaymsg -q output HEADLESS-1 enable; sleep 2
  gone_case "piscada $i"; again "piscada $i" "$i"
done
"$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2
swaymsg -q output HEADLESS-1 disable; sleep 0.1; swaymsg -q output HEADLESS-1 enable; sleep 2
# Curta demais para se exigir que feche: o que não pode é ficar aberta sem o teclado
if ! dead $pid; then wtype -k Escape; sleep 1; fi
if dead $pid; then ok "piscada de 100 ms: fechada, ou o Esc a fecha"; else fail "piscada de 100 ms: aberta sem teclado"; kill $pid; fi
wait $pid 2>/dev/null
# No Sway 1.10, a primeira superfície com o teclado depois de uma piscada destas pode vir sem ele (o foco dele fica na
# que perdeu a saída); fechada essa, a seguinte o recebe
"$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2; kill $pid 2>/dev/null; wait $pid 2>/dev/null; sleep 1
again "piscada de 100 ms"
"$menu" --confirm reboot >>/tmp/app.log 2>&1 & pid=$!; sleep 2
swaymsg -q output HEADLESS-1 disable; sleep 1; swaylock -c 202020 >>/tmp/app.log 2>&1 & locker=$!; sleep 2
swaymsg -q output HEADLESS-1 enable; sleep 3; kill -USR1 $locker; wait $locker 2>/dev/null; sleep 2
gone_case "bloqueada enquanto fora"; again "bloqueada enquanto fora"
check "piscadas: nada roda" no_actions
swaymsg -q output HEADLESS-2 enable; sleep 1

open_on_1 "$menu" --confirm reboot; all_off; sleep 1
wtype -k Right; wtype -k Return; sleep 2
check "confirmação com a tela apagada: o Enter em Reiniciar não age" no_actions
sleep 65
check "confirmação com a tela apagada: a contagem não age" no_actions
check "confirmação com a tela apagada: segue aberta" kill -0 $pid
all_on; sleep 45
check "tela acesa: a contagem recomeçou" no_actions
ticks=300 wait_for has_actions
check "tela acesa: a contagem age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# A tela apagada no meio da contagem: ao acender ela recomeça, não segue de onde estava
open_on_1 "$menu" --confirm reboot; sleep 5; all_off; sleep 45; all_on; sleep 30
check "apagada no meio: a contagem recomeçou" no_actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
# A tela bloqueada por cima: a confirmação segue mapeada por baixo, sem ser vista
open_on_1 "$menu" --confirm reboot
swaylock -c 202020 >>/tmp/app.log 2>&1 & locker=$!
sleep 70
check "bloqueada: a contagem não age" no_actions
check "bloqueada: a confirmação segue" kill -0 $pid
kill -USR1 $locker; wait $locker 2>/dev/null; sleep 45
check "desbloqueada: a contagem recomeçou" no_actions
ticks=300 wait_for has_actions
check "desbloqueada: a contagem age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# O s2idle: o programa parado, e os dois relógios andando (o monotônico não para sempre). Vencida enquanto dormia, a contagem
# não age ao acordar, e recomeça
: > /tmp/actions
open_on_1 "$menu" --confirm reboot; sleep 50; kill -STOP $pid; sleep 15; kill -CONT $pid; sleep 5
check "vencida num s2idle: a contagem não age ao acordar" no_actions
check "vencida num s2idle: a confirmação segue" kill -0 $pid
sleep 35
check "vencida num s2idle: a contagem recomeçou" no_actions
ticks=350 wait_for has_actions
check "vencida num s2idle: a contagem age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
# A máquina ocupada, com paradas de 2 s: a contagem não recomeça a cada uma
: > /tmp/actions
open_on_1 "$menu" --confirm reboot; start=$SECONDS
while ! has_actions && [ $((SECONDS - start)) -lt 75 ]; do kill -STOP $pid 2>/dev/null; sleep 2; kill -CONT $pid 2>/dev/null; sleep 0.7; done
check "paradas de 2 s: a contagem chega ao fim" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

grep -q "CRITICAL\|panicked" /tmp/app.log && { fail "avisos no log"; grep "CRITICAL\|panicked" /tmp/app.log; }
exit $failed
