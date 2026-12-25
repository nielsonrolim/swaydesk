#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# O menu da sessão e a confirmação não agem sem serem vistos: com as saídas apagadas (o sway-idle, o atalho
# niri), a tela bloqueada por cima ou sem saída nenhuma. Os nomes que a suíte monta: swaydesk-session-menu,
# swaydesk-vpointer.
# Sai com 1 se algum caso falhar. Roda em swaydesk-smoke:debian13:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     $(for c in session-menu vpointer; do
#         echo "-v $PWD/rust/target/debian13/release/swaydesk-$c:/bin/swaydesk-$c:ro"; done) \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-unseen.sh
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-gone.sh

# Controle: com o menu à vista, a tecla roda a ação
open_on_1 "$menu"; wtype l; sleep 1
check "controle: a tecla l no menu à vista roda o bloqueio" grep -qx lock /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# As saídas apagadas (o sway-idle, e o $mod+Shift+p do perfil de atalhos niri): a saída fica na lista. Nem a
# contagem nem uma tecla apertada para acordar a tela agem
all_off() { swaymsg -q 'output * power off'; }
all_on() { swaymsg -q 'output * power on'; }
open_on_1 "$menu"; all_off; sleep 1
wtype r; wtype p; wtype e; wtype s; sleep 1
check "menu com a tela apagada: as letras não agem" no_actions
check "menu com a tela apagada: segue aberto" kill -0 $pid
all_on; sleep 4.5; wtype r; sleep 1
check "menu com a tela acesa: a letra age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
open_on_1 "$menu"; all_off; sleep 1; wtype l; sleep 1
check "tela apagada: o bloqueio age (é seguro)" grep -qx lock /tmp/actions
all_on; kill $pid 2>/dev/null; wait $pid 2>/dev/null
# A tecla que acorda a tela: o swayidle a religa, e o religamento pode chegar antes da tecla
open_on_1 "$menu"; all_off; sleep 3; all_on; wtype r; sleep 0.5
check "a tecla que acorda a tela não age" no_actions
sleep 4.5; wtype r; sleep 1
check "a tecla seguinte age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# A segunda tecla, logo depois de a que acordou a tela, também não age (nem a repetição de uma tecla segurada)
open_on_1 "$menu"; all_off; sleep 3; all_on; wtype r; sleep 0.3; wtype r; sleep 0.3
check "a segunda tecla logo depois não age" no_actions
sleep 1.4; wtype r; sleep 0.3
check "dois segundos depois ainda não" no_actions
sleep 3; wtype r; sleep 0.5
check "três segundos depois, age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
# Aberto com a tela apagada: a tecla que a acorda no primeiro segundo não age
swaymsg -q "[app_id=typer] move container to output HEADLESS-1, focus"; all_off; sleep 1
: > /tmp/actions; "$menu" >>/tmp/app.log 2>&1 & pid=$!; sleep 0.6; all_on; wtype r; sleep 0.5
check "aberto com a tela apagada: a primeira tecla não age" no_actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
all_on

# A tecla segurada que acorda a tela: a repetição não age
open_on_1 "$menu"; all_off; sleep 3; all_on; wtype -P r -s 2500 -p r; sleep 0.5
check "a tecla segurada não age" no_actions
sleep 2; wtype r; sleep 0.5
check "solta e apertada de novo, age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null
# O Enter num botão decide no aperto, não no clicked que o GTK emite depois
open_on_1 "$menu"; wtype -k Right; sleep 0.3; all_off; sleep 3; all_on; wtype -k Return; sleep 2
check "o Enter que acorda a tela não age" no_actions
sleep 2.5; wtype -k Return; sleep 0.5
check "o Enter seguinte age" grep -qx logout /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# Na confirmação, Enter e espaço com um modificador não agem (como no menu)
open_on_1 "$menu" --confirm reboot; wtype -k Right; sleep 0.3
wtype -M ctrl -k space -m ctrl; wtype -M shift -k Return -m shift; wtype -M alt -k Return -m alt; sleep 1
check "confirmação: com Ctrl, Shift ou Alt nada roda" no_actions
wtype -k Return; sleep 0.5
check "confirmação: o Enter sozinho age" grep -qx reboot /tmp/actions
kill $pid 2>/dev/null; wait $pid 2>/dev/null

# Um Sway lento ou mudo não segura o menu, e uma resposta velha não age. O swaymsg falso (só para o menu) pergunta na
# hora e entrega depois de /tmp/delay segundos
mkdir -p /tmp/slow
printf '#!/bin/sh\nd=$(cat /tmp/delay); out=$(%s "$@"); sleep "$d"; printf "%%s" "$out"\n' "$(command -v swaymsg)" > /tmp/slow/swaymsg
chmod +x /tmp/slow/swaymsg
slow() { echo "$1" > /tmp/delay; open_on_1 env PATH=/tmp/slow:$PATH "$menu"; }
done_menu() { kill $pid 2>/dev/null; wait $pid 2>/dev/null; }
slow 30; wtype r; wtype -k Escape; sleep 0.4
check "Sway mudo: o Esc fecha na hora" dead $pid
check "Sway mudo: nada roda" no_actions; done_menu
slow 30; wtype r; sleep 3
check "Sway mudo: a ação não roda" no_actions; wtype l; sleep 0.5
check "Sway mudo: o bloqueio roda na hora" grep -qx lock /tmp/actions; done_menu
slow 0.2; wtype r; sleep 1
check "Sway um pouco lento: a tecla age" grep -qx reboot /tmp/actions; done_menu
slow 0.3; wtype r; sleep 0.05; wtype -k Escape; sleep 1
check "resposta depois de o menu fechar: nada roda" no_actions; done_menu
slow 0.4; wtype r; sleep 0.1; all_off; sleep 1.5
check "resposta depois de a tela apagar: nada roda" no_actions; all_on; done_menu
slow 0.4; wtype r; sleep 0.1; echo 0.05 > /tmp/delay; wtype s; sleep 1.5
check "pergunta mais nova: só a dela age" sh -c '[ "$(cat /tmp/actions)" = suspend ]'; done_menu

# Uma resposta atrasada isolada não custa 3 s numa tela que nunca apagou: só a ação daquela hora é recusada
slow 0.8; sleep 0.2; echo 0.05 > /tmp/delay; sleep 0.5; wtype r; sleep 1
check "uma resposta atrasada, e a tecla seguinte age" grep -qx reboot /tmp/actions; done_menu
# Outra tela apagada não conta: a primeira pergunta já sabe em qual o menu está
swaymsg -q output HEADLESS-2 power off; open_on_1 "$menu"; wtype r; sleep 1
check "a outra tela apagada: a tecla age" grep -qx reboot /tmp/actions
done_menu; swaymsg -q output HEADLESS-2 power on

grep -q "CRITICAL\|panicked" /tmp/app.log && { fail "avisos no log"; grep "CRITICAL\|panicked" /tmp/app.log; }
exit $failed
