#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: com o UID 64000, e não o seu,
# o pgrep -u da sua sessão não os acha.
# Testa a tampa do notebook sem um perfil salvo (swaydesk-displays): fechada, a tela interna apaga se há um monitor aceso; aberta, volta como
# estava. Nunca fica sem tela, e uma que a pessoa desligou não volta. A tampa e a tela interna são de mentira (lib-lid.sh). Roda como o
# headless-displays-lid.sh, com o mesmo docker run (/bin/swaydesk-displays, /bin/wtype, o passwd com o UID 64000 e /out).
# Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-lid.sh

lid open; start_daemon
lid closed
expect "fechar a tampa apaga a interna" "$outer" "$(wait_layout "$outer")"
expect "e fica assim" "$outer" "$(steady)"
lid open
expect "abrir a traz de volta no lugar" "$both" "$(wait_layout "$both")"
expect "e fica assim" "$both" "$(steady)"
right="HEADLESS-1:1024,0,1280x800 HEADLESS-2:0,0,1024x768"
swaymsg -q "output HEADLESS-1 position 1024 0, output HEADLESS-2 position 0 0"; sleep 1
lid closed; wait_layout "HEADLESS-2:0,0,1024x768" > /dev/null; lid open
expect "também à direita do monitor" "$right" "$(wait_layout "$right")"

reset; stop_daemon
lid closed
expect "sem o serviço no ar, a tampa não apaga nada: ninguém acenderia a interna depois" "$both" "$(layout)"
swaymsg -q output HEADLESS-1 disable; lid open; lid closed; swaymsg -q output HEADLESS-2 disable; lid closed
expect "mas ainda acende, se não há monitor" "HEADLESS-1" "$(wait_for inner_on; layout | cut -d: -f1)"
start_daemon

reset; swaymsg -q output HEADLESS-1 disable; sleep 1; lid closed; lid open
expect "a que a pessoa desligou não volta" "$outer" "$(steady)"

reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q output HEADLESS-1 enable
expect "a que a pessoa liga com a tampa fechada fica" "2" "$(steady | wc -w)"

reset; lid closed & late=$!; sleep 0.15; lid open; wait $late
expect "fechar e abrir rápido: vale a tampa aberta" "$both" "$(steady)"
reset; lid open & late=$!; sleep 0.15; lid closed; wait $late
expect "e abrir e fechar rápido: vale a fechada" "$outer" "$(steady)"

reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q reload
expect "o reload com a tampa fechada não a deixa acesa" "$outer" "$(sleep 1.5; wait_layout "$outer")"
lid open
expect "e ela ainda volta ao lugar" "$both" "$(wait_layout "$both")"

reset; stop_daemon; printf 'state:      closed\n' > "$SWAYDESK_LID_ROOT/LID0/state"; start_daemon
expect "o serviço sobe com a tampa já fechada" "$outer" "$(wait_layout "$outer")"
lid open
expect "e ela volta ao abrir" "$both" "$(wait_layout "$both")"
stop_daemon; swaymsg -q output HEADLESS-2 disable; printf 'state:      closed\n' > "$SWAYDESK_LID_ROOT/LID0/state"; start_daemon
swaymsg -q output HEADLESS-2 enable
expect "o serviço sobe com a tampa fechada e o monitor apagado: a interna apaga quando ele acende" "$outer" "$(wait_layout "$outer")"

# Uma escala que o app não oferece, posta no config do Sway
reset; swaymsg -q output HEADLESS-2 scale 5; sleep 1; lid closed; wait_for inner_off; lid open
five="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,204x153"
expect "com um monitor na escala 5, a interna também volta, e ele fica como estava" "$five" "$(wait_layout "$five")"

reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q 'output * power off'
expect "as telas apagadas pela inatividade não acendem a interna" "$outer" "$(steady)"
swaymsg -q 'output * power on'; lid open; wait_layout "$both" > /dev/null

reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q output HEADLESS-2 disable
expect "o monitor apaga com o mesmo conjunto: a interna acende" "HEADLESS-1" "$(wait_for inner_on; layout | cut -d: -f1)"
swaymsg -q output HEADLESS-2 enable
expect "e, quando ele volta, a interna apaga de novo" "$outer" "$(wait_layout "$outer")"
reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q output HEADLESS-2 disable; sleep 0.15; swaymsg -q output HEADLESS-2 enable
expect "também se ele só piscar" "$outer" "$(sleep 1.5; wait_layout "$outer")"
reset

# O perfil some, ou o arquivo dele, com a tampa fechada
write_profile 0 1280; swaymsg -q reload; sleep 1.5; lid closed; wait_layout "$outer" > /dev/null; rm "$profiles"; lid open
expect "a que o perfil apagou volta mesmo sem ele" "$both" "$(wait_layout "$both")"

# O app Telas, sem perfil e com a tampa fechada
kept="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,682x512"
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; keys -k Tab -k Return; wait_for has_windows 1; sleep 1; close_app; lid open
expect "o Manter com a tampa fechada não guarda a interna como desligada" "$kept" "$(wait_layout "$kept")"
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; lid open
expect "a tampa abre com a pergunta aberta: a interna acende na hora" "2" "$(sleep 0.5; layout | wc -w)"
keys -k Escape
expect "e continua acesa depois do Desfazer" "$both" "$(wait_layout "$both"; sleep 2)"
expect "de vez" "$both" "$(steady)"
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; lid open; sleep 1; keys -k Escape; sleep 0.1; lid closed; wait_for has_windows 1
expect "a tampa fecha no meio do Desfazer: a interna apaga" "yes" "$(sleep 2; wait_for inner_off && echo yes || echo no)"
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; lid open; sleep 1; lid closed; sleep 1; keys -k Tab -k Return; wait_for has_windows 1
expect "a tampa abre e fecha com a pergunta aberta, e o Manter: a interna apaga" "yes" "$(wait_for inner_off && echo yes || echo no)"
close_app
reset; lid closed; wait_layout "$outer" > /dev/null; swaymsg -q output HEADLESS-1 enable; sleep 1.5
swaymsg -q focus output HEADLESS-1; env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab; sleep 0.3; keys -k space; sleep 0.5; ask; wait_for inner_off; keys -k Escape
expect "o Desfazer traz de volta a interna que a pessoa tinha ligado com a tampa fechada" "2" "$(sleep 3; layout | wc -w)"
close_app
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; lid open; pkill -u "$(id -u)" -KILL -f '/bin/swaydesk-displays$'; sleep 1; lid open
expect "também se o app cair com a pergunta aberta" "$both" "$(wait_layout "$both")"

# displays = false no meio, com a tampa fechada: abrir ainda traz a que nós apagamos (o "apply lid" do config do Sway), e nada mais
reset; lid closed; wait_layout "$outer" > /dev/null; stop_daemon
printf '[enabled]\ndisplays = false\n' > "$HOME/.config/swaydesk/config.toml"
opened() { echo 'state:      open' > "$SWAYDESK_LID_ROOT/LID0/state"; /bin/swaydesk-displays apply lid 2>>/out/apply.log; }
write_profile 1024 0; opened
expect "com displays = false, abrir a tampa ainda religa a interna, e não aplica o perfil" "$both" "$(wait_layout "$both" > /dev/null; sleep 1; layout)"
opened
expect "nem depois" "$both" "$(layout)"
rm "$HOME/.config/swaydesk/config.toml"; opened
expect "ligado outra vez, aplica" "HEADLESS-1:1024,0,1280x800 HEADLESS-2:0,0,1024x768" "$(layout)"
start_daemon

# O cabo. Os números das saídas tiradas não voltam: o monitor seguinte é outro nome
reset; lid closed; wait_layout "$outer" > /dev/null
before=$(date +%s%N); swaymsg -q output HEADLESS-2 unplug
until inner_on || (( $(date +%s%N) - before > 5000000000 )); do sleep 0.02; done
took=$(( ($(date +%s%N) - before) / 1000000 )); echo "cabo tirado com a tampa fechada: a interna acendeu em $took ms"
expect "tirar o cabo com a tampa fechada acende a interna em menos de 1 s" "yes" "$( (( took < 1000 )) && echo yes || echo "$took ms")"
expect "sem esperar os eventos se juntarem" "yes" "$(tail -1 /out/daemon.log | grep -q '(no screen on)' && echo yes || tail -1 /out/daemon.log)"
swaymsg -q create_output; sleep 3
expect "outro monitor: a interna volta a apagar" "0 1" "$(layout | grep -c HEADLESS-1) $(layout | wc -w)"
lid open; sleep 2
expect "e acende ao abrir" "1 2" "$(layout | grep -c HEADLESS-1) $(layout | wc -w)"

expect "nenhum aviso do GTK" "0" "$(grep -c -i 'critical\|warning' /out/app.log)"
# O laço da sessão reabre o serviço quando o swaymsg que assina os eventos acaba: ele tem de sair
pkill -u "$(id -u)" -P $daemon -x swaymsg
gone() { ! kill -0 $daemon 2>/dev/null; }
expect "o serviço sai quando o Sway fecha os eventos" "yes" "$(wait_for gone && echo yes || echo no)"
stop_daemon
exit $failed
