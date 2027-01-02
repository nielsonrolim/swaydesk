#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: com o UID 64000, e não o seu,
# o pgrep -u da sua sessão não os acha.
# Testa o app Telas (swaydesk-displays) com a tampa do notebook num Sway headless com dois monitores. A tampa é de mentira
# (SWAYDESK_LID_ROOT), e a HEADLESS-1 faz de tela interna (SWAYDESK_INTERNAL_OUTPUT). Roda dentro do contêiner
# swaydesk-smoke:debian13, com o repositório em /repo, o binário em /bin, o wtype em /bin e uma pasta gravável em /out (as capturas).
# O passwd é uma cópia do seu com uma linha para o UID 64000, sem a qual o wtype e o dbus-daemon não sobem:
#
#   docker run --rm --memory 10g --memory-swap 10g -u 64000:64000 -v /caminho/do/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-displays:/bin/swaydesk-displays:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     -v /caminho/do/wtype:/bin/wtype:ro -v /tmp/out:/out swaydesk-smoke:debian13 /repo/rust/scripts/headless-displays-lid.sh
#
# O Manter com a tampa fechada guarda a tela interna como o perfil a tinha, e abrir a tampa a traz de volta, ao lado do monitor e
# nunca por cima dele. A tampa que muda com a pergunta aberta, ou com uma mudança por aplicar, também vale. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-lid.sh

lid open
/bin/swaydesk-displays daemon 2>>/out/daemon.log & daemon=$!

# keep_closed NOME X-DA-INTERNA X-DO-MONITOR LAYOUT-ESPERADO: com a tampa fechada, muda a escala do monitor para 1,5 (682x512), Mantém e abre
keep_closed() {
  local name=$1 inner=$2 outer=$3 want=$4 both="HEADLESS-1:$2,0,1280x800 HEADLESS-2:$3,0,1024x768"
  write_profile "$inner" "$outer"; swaymsg -q reload
  expect "$name: o perfil vale com a tampa aberta" "$both" "$(wait_layout "$both")"
  lid closed
  expect "$name: fechada, só o monitor" "HEADLESS-2:$outer,0,1024x768" "$(wait_layout "HEADLESS-2:$outer,0,1024x768")"
  env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
  wait_for has_windows 1; sleep 1.5
  keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
  keys -M ctrl -k Return -m ctrl; wait_for has_windows 2; sleep 0.7
  grim "/out/lid-$inner-confirm.png"
  keys -k Tab -k Return; wait_for has_windows 1; sleep 1
  grim "/out/lid-$inner-kept.png"
  expect "$name: o Manter guarda a interna ligada e a escala nova" "True 1.5" "$(python3 -c "import json
p = json.load(open('$profiles'))['profiles'][0]['outputs']
print(p['$k1']['enabled'], p['$k2']['scale'])")"
  expect "$name: e ela segue apagada com a tampa fechada" "1" "$(layout | wc -w)"
  pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; wait_for has_windows 0
  lid open
  expect "$name: abrir a tampa traz a interna, encostada no monitor" "$want" "$(wait_layout "$want")"
}
keep_closed "interna à esquerda" 0 1280 "HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,682x512"
keep_closed "interna à direita" 1024 0 "HEADLESS-1:682,0,1280x800 HEADLESS-2:0,0,682x512"

# A tampa muda com o app no meio de uma mudança. open_app: a janela aberta, com a escala do monitor já em 1,5 e ainda sem Aplicar
both="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,1024x768" kept="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,682x512"
open_app() {
  env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
  wait_for has_windows 1; sleep 1.5
  keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
}
start() {  # o par de volta, a tampa em $1 e o app aberto no monitor
  pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; wait_for has_windows 0
  lid open; write_profile 0 1280; swaymsg -q reload; wait_layout "$both" > /dev/null
  [ "$1" = closed ] && { lid closed; wait_layout "HEADLESS-2:1280,0,1024x768" > /dev/null; }
  # A interna em primeiro na lista do Sway, como no login: uma tela religada vai para o fim, e as desligadas são as últimas
  [ "$1" = open ] && { swaymsg -q output HEADLESS-2 disable; sleep 0.5; swaymsg -q output HEADLESS-2 enable; wait_layout "$both" > /dev/null; }
  swaymsg -q focus output HEADLESS-2; open_app
}
ask() { keys -M ctrl -k Return -m ctrl; wait_for has_windows 2; sleep 0.7; }
keep() { keys -k Tab -k Return; wait_for has_windows 1; }
start closed; ask; lid open; keep
expect "a tampa abre com a pergunta aberta: o Manter traz a interna" "$kept" "$(wait_layout "$kept")"
start closed; ask; lid open; keys -k Escape
expect "e o Desfazer também" "$both" "$(wait_layout "$both")"
start closed; lid open; wait_layout "$both" > /dev/null; sleep 1; ask; keep
expect "a tampa abre antes do Aplicar: a interna segue ligada" "$kept" "$(wait_layout "$kept")"
start open; ask; lid closed; keep
expect "a tampa fecha com a pergunta aberta: o Manter apaga a interna" "HEADLESS-2:1280,0,682x512" "$(wait_layout "HEADLESS-2:1280,0,682x512")"
lid open
expect "e ela volta ao abrir" "$kept" "$(wait_layout "$kept")"
start open; lid closed; wait_layout "HEADLESS-2:1280,0,1024x768" > /dev/null; sleep 1; ask
expect "a tampa fecha antes do Aplicar: a interna não acende" "1" "$(layout | wc -w)"
keys -k Escape; wait_for has_windows 1; sleep 1; keys -M ctrl -k Return -m ctrl; wait_for has_windows 2; sleep 0.7
expect "depois do Desfazer, a mudança continua no app: dá para aplicar de novo" "2 HEADLESS-2:1280,0,682x512" "$(windows) $(layout)"
keep; lid open
expect "e ela também volta ao abrir" "$kept" "$(wait_layout "$kept")"
start open
/bin/swaydesk-vpointer --size 2304x800 move 1580 250 press sleep 3000 release & dragging=$!
sleep 1.5; keys -M ctrl -k Return -m ctrl; sleep 1
expect "com uma tela ainda segurada, o Ctrl+Enter não aplica" "1" "$(windows)"
wait $dragging; sleep 0.5; ask
expect "e aplica depois de soltar" "2" "$(windows)"
keys -k Escape; wait_for has_windows 1
# O arraste segura as telas do app: o que mudou no meio dele vale ao soltar. O ponteiro aperta a interna no desenho, e o layout é o das duas
start open
/bin/swaydesk-vpointer --size 2304x800 move 1580 250 press sleep 4000 release & dragging=$!
sleep 1.5; lid closed; wait_layout "HEADLESS-2:1280,0,1024x768" > /dev/null; wait $dragging; sleep 0.5; ask
expect "a tampa fecha no meio de um arraste: a interna não acende" "1" "$(layout | wc -w)"
keys -k Escape; wait_for has_windows 1
pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; wait_for has_windows 0

expect "nenhum aviso do GTK" "0" "$(grep -c -i 'critical\|warning' /out/app.log)"
kill $daemon 2>/dev/null
exit $failed
