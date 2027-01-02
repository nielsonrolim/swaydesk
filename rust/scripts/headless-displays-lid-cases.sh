#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: com o UID 64000, e não o seu,
# o pgrep -u da sua sessão não os acha.
# Os casos difíceis da tampa do notebook no app Telas (swaydesk-displays): as janelas que voltam, o Desfazer depois de abrir a tampa, o
# monitor preto ou que cai sozinho, e a tampa com o serviço fora do ar. Roda como o headless-displays-lid.sh, com o mesmo docker run
# (/bin/swaydesk-displays, /bin/wtype, o passwd com o UID 64000 e /out). Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-lid.sh

state() { printf 'state:      %s\n' "$1" > "$SWAYDESK_LID_ROOT/LID0/state"; }  # a tampa muda sem o bindswitch
# Alguma vez, em $1 segundos, a interna esteve apagada?
ever_off() {
  local end=$(( $(date +%s%N) + $1 * 1000000000 ))
  while (( $(date +%s%N) < end )); do inner_off && { echo yes; return; }; sleep 0.02; done
  echo no
}

# Quantas vezes, em $1 segundos, a interna acende ou apaga
changes() {
  local end=$(( $(date +%s%N) + $1 * 1000000000 )) n=0 was now; was=$(inner_on && echo on || echo off)
  while (( $(date +%s%N) < end )); do now=$(inner_on && echo on || echo off); [ "$now" = "$was" ] || n=$((n + 1)); was=$now; sleep 0.02; done
  echo $n
}

# Um processo segura a vez por $1 segundos, como o serviço faria
hold_turn() {
  python3 -c 'import fcntl, sys, time; lock = open(sys.argv[1], "w"); fcntl.flock(lock, fcntl.LOCK_EX); time.sleep(float(sys.argv[2]))' \
    "$XDG_RUNTIME_DIR/sway-displays-turn.lock" "$1" &
  sleep 0.5
}

cat > /tmp/win.py <<'PY'
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
GLib.set_prgname(sys.argv[1])
w = Gtk.Window(title=sys.argv[1]); w.connect("destroy", Gtk.main_quit); w.show_all(); Gtk.main()
PY
# "a:HEADLESS-1 b:HEADLESS-2": a tela de cada janela
places() {
  swaymsg -r -t get_tree | python3 -c 'import json, sys
found = []
def walk(node, output):
    if node["type"] == "output": output = node["name"]
    if node.get("app_id") in ("a", "b", "c"): found.append("%s:%s" % (node["app_id"], output))
    for child in node["nodes"] + node["floating_nodes"]: walk(child, output)
walk(json.load(sys.stdin), None)
print(" ".join(sorted(found)))'
}
are_at() { [ "$(places)" = "$1" ]; }
wait_places() { wait_for are_at "$1"; places; }
win() { swaymsg -q "focus output $2; workspace $3"; python3 /tmp/win.py "$1" 2>/dev/null & wait_for eval "places | grep -q '$1:$2'"; }

lid open; start_daemon; reset
# As janelas: duas áreas na interna e uma no monitor. O Sway devolve cada área à tela pela marca, modelo e série dela, que as telas de
# mentira não têm (são todas iguais): a linha "workspace N output" diz de qual ela é
swaymsg -q 'workspace 3 output HEADLESS-1; workspace 4 output HEADLESS-1; workspace 5 output HEADLESS-2'
win a HEADLESS-1 3; win b HEADLESS-1 4; win c HEADLESS-2 5
home="a:HEADLESS-1 b:HEADLESS-1 c:HEADLESS-2" away="a:HEADLESS-2 b:HEADLESS-2 c:HEADLESS-2"
expect "as janelas, antes" "$home" "$(wait_places "$home")"
lid closed
expect "fechada, todas vão para o monitor" "$away" "$(wait_places "$away")"
lid open
expect "aberta, as da interna voltam" "$home" "$(wait_places "$home")"
write_profile 0 1280; swaymsg -q reload; sleep 1.5; lid closed
expect "com um arranjo salvo, também vão" "$away" "$(wait_places "$away")"
lid open
expect "e voltam" "$home" "$(wait_places "$home")"
lid closed; wait_places "$away" > /dev/null; swaymsg -q reload; sleep 2; lid open
expect "e depois de um reload com a tampa fechada" "$home" "$(wait_places "$home")"
swaymsg -q '[app_id=a] kill; [app_id=b] kill; [app_id=c] kill'

# A interna que a pessoa desligou num arranjo salvo, sem marca: o resgate não muda a escala dela
reset; swaymsg -q output HEADLESS-1 scale 2; sleep 0.5
write_profile 0 1280; python3 - "$profiles" "$k1" <<'PY'
import json, sys
path, key = sys.argv[1:]
data = json.load(open(path)); data["profiles"][0]["outputs"][key]["enabled"] = False
json.dump(data, open(path, "w"))
PY
lid closed; wait_for inner_off; swaymsg -q output HEADLESS-2 disable; wait_for inner_on
expect "sem monitor, a interna que a pessoa desligou acende na escala dela" "640x400" "$(layout | sed 's/.*,//')"
swaymsg -q output HEADLESS-2 enable

# O Desfazer depois de abrir a tampa, e o Aplicar outra vez
kept="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,682x512"
reset; lid closed; wait_layout "$outer" > /dev/null; open_app; ask; lid open; wait_for inner_on
{ sleep 0.3; keys -k Escape; } & expect "o Desfazer com a tampa já aberta não apaga a interna nem por um instante" "no" "$(ever_off 3)"
wait_for has_windows 1
expect "e volta ao de antes" "$both" "$(wait_layout "$both"; sleep 1)"
sleep 1; ask
expect "e Aplicar outra vez não apaga a interna" "$kept" "$(wait_layout "$kept")"
keys -k Tab -k Return; wait_for has_windows 1; sleep 1
expect "nem o Manter" "$kept" "$(layout)"
expect "que a guarda ligada" "True" "$(python3 -c "import json; print(json.load(open('$profiles'))['profiles'][0]['outputs']['$k1']['enabled'])")"

# De "só a interna" o Desfazer volta a "só o monitor": ele acende primeiro, e só então a interna apaga. Pelo arquivo que o app deixa ao cair
reset; swaymsg -q "output HEADLESS-1 disable"; wait_for inner_off
python3 - "$pending" <<'PY'
import json, sys
side = lambda on, x: {"enabled": on, "position": [x, 0], "scale": 1.0, "transform": "normal", "adaptive_sync": False}
json.dump({"outputs": [["HEADLESS-1", side(False, 0)], ["HEADLESS-2", side(True, 1280)]]}, open(sys.argv[1], "w"))
PY
swaymsg -q "output HEADLESS-1 enable, output HEADLESS-2 disable"
expect "o Desfazer que volta a só o monitor, com a tampa aberta" "$outer no" "$(sleep 3; layout) $([ -e "$pending" ] && echo yes || echo no)"

# O Manter e a janela a fechar logo em seguida: a tampa, que fechou com a pergunta aberta, ainda vale
reset; open_app; ask; state closed; hold_turn 2; keys -k Tab -k Return; sleep 0.7; swaymsg -q '[app_id="org.swaydesktop.Displays"] kill'
expect "a tampa vale mesmo com o app a sair" "yes" "$(sleep 3; inner_off && echo yes || echo no)"

# A tampa fecha com a pergunta aberta e, antes de ela valer, outro Aplicar já tem a pergunta dele na tela (a trava da prévia, aqui segura
# por um processo): o arranjo de antes não cobre o que está a ser perguntado
reset; open_app; ask; state closed; hold_turn 4; keys -k Tab -k Return; wait_for has_windows 1; sleep 0.5
python3 -c 'import fcntl, sys, time; lock = open(sys.argv[1], "w"); fcntl.flock(lock, fcntl.LOCK_EX); time.sleep(9)' \
  "$XDG_RUNTIME_DIR/sway-displays-preview.lock" & question=$!
sleep 0.5; swaymsg -q output HEADLESS-2 scale 2
expect "a tampa que espera não mexe no arranjo de uma pergunta nova" "HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,512x384" "$(sleep 5; layout)"
wait $question
expect "e vale depois da resposta" "yes" "$(wait_for inner_off && sleep 1 && inner_off && echo yes || echo no)"

# O monitor desligado no app, sem Aplicar, e a tampa fecha: nada ficaria ligado
reset; swaymsg -q focus output HEADLESS-2; env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab; sleep 0.3; keys -k space; sleep 0.5; lid closed; wait_for inner_off; sleep 1
keys -M ctrl -k Return -m ctrl
expect "o Aplicar recusa um arranjo sem nenhuma tela" "$outer 1" "$(sleep 2; layout) $(windows)"

# O monitor preto depois da suspensão, com um arranjo salvo: a interna nunca apaga
reset; write_profile 0 1280; swaymsg -q reload; sleep 1.5
printf '%s\nHEADLESS-2\n' "$SWAYSOCK" > "$XDG_RUNTIME_DIR/sway-displays-dark"; state closed
swaymsg -q reload & expect "o monitor preto e um reload: a única tela acesa não pisca" "no" "$(ever_off 3)"
/bin/swaydesk-displays apply 2>>/out/apply.log & expect "nem num apply repetido" "no" "$(ever_off 2)"
# Abrir e fechar a tampa não faz o monitor preto mostrar imagem
lid open; sleep 1; lid closed & expect "nem depois de abrir e fechar a tampa" "no" "$(ever_off 3)"
# O mesmo, com um arranjo de só o monitor: abrir a tampa porque ele está preto não apaga a interna
only_monitor() {
  write_profile 0 1280; python3 - "$profiles" "$k1" <<'PY'
import json, sys
path, key = sys.argv[1:]
data = json.load(open(path)); data["profiles"][0]["outputs"][key]["enabled"] = False
json.dump(data, open(path, "w"))
PY
}
# Uma linha do 99-local.conf que desliga a interna não briga com isso: ela não pisca sem parar
lid open; echo 'output HEADLESS-1 disable' > "$HOME/.config/sway/config.d/99-local.conf"; swaymsg -q reload; sleep 2.5
expect "com uma linha no 99-local.conf que a desliga, a interna acende e não pisca" "yes 0" "$(inner_on && echo yes || echo no) $(changes 6)"
rm "$HOME/.config/sway/config.d/99-local.conf"; swaymsg -q reload; sleep 2; lid closed
only_monitor; lid open & expect "com um arranjo de só o monitor, abrir a tampa também não a apaga" "no" "$(ever_off 3)"
swaymsg -q reload; sleep 2.5
expect "nem um reload com a tampa aberta" "yes" "$(inner_on && echo yes || echo no)"
# Outro monitor que entra ou sai não faz o preto mostrar imagem
state closed; swaymsg -q create_output; sleep 2
third=$(layout | tr ' ' '\n' | cut -d: -f1 | grep -v 'HEADLESS-[12]$')
expect "com um terceiro monitor aceso e a tampa fechada, a interna apaga" "yes $third" "$(wait_for inner_off && echo yes || echo no) $third"
swaymsg -q output "$third" unplug
expect "e acende quando só sobra o preto" "yes" "$(wait_for inner_on && sleep 1 && inner_on && echo yes || echo no)"
rm "$XDG_RUNTIME_DIR/sway-displays-dark"

# Fechar, abrir e fechar no meio das tentativas: o monitor não caiu, então a interna apaga
reset; lid closed & late=$!; wait_for inner_off; state open; wait_for inner_on; lid closed; wait $late
expect "fechar, abrir e fechar depressa: a interna apaga" "$outer" "$(wait_layout "$outer")"

# A tampa fecha com o monitor desligado, sem nenhum evento das telas; ele liga depois
reset; swaymsg -q output HEADLESS-2 disable; sleep 1.5; lid closed; sleep 1; swaymsg -q output HEADLESS-2 enable
expect "o monitor ligado depois de fechar a tampa: a interna apaga" "$outer" "$(wait_layout "$outer")"

# A tampa fecha com a pergunta aberta e ninguém para acender a interna depois: ela não apaga
reset; stop_daemon; open_app; ask; state closed; keys -k Tab -k Return; wait_for has_windows 1
expect "sem o serviço, o Manter com a tampa fechada não apaga a interna" "$kept" "$(steady)"
reset; start_daemon; open_app; ask; state closed
printf '[enabled]\ndisplays = false\n' > "$HOME/.config/swaydesk/config.toml"; keys -k Tab -k Return; wait_for has_windows 1
expect "nem com displays = false" "$kept" "$(steady)"
lid open; close_app; lid closed
expect "nem a tampa apaga alguma coisa com displays = false" "2" "$(steady | wc -w)"
mv "$profiles" /tmp/kept.json; swaymsg -q reload
expect "nem o serviço que ainda está no ar, num reload sem arranjo salvo" "2" "$(sleep 1; steady | wc -w)"
mv /tmp/kept.json "$profiles"
swaymsg -q output HEADLESS-2 scale 1; /bin/swaydesk-displays apply 2>>/out/apply.log
expect "e o apply à mão ainda aplica o arranjo do monitor" "$kept" "$(wait_layout "$kept")"
rm "$HOME/.config/swaydesk/config.toml"

# Uma mudança na própria interna, ainda sem Aplicar, com a tampa a fechar e abrir no meio
reset; swaymsg -q focus output HEADLESS-1; env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
lid closed; wait_for inner_off; sleep 1; lid open; wait_for inner_on; sleep 1; ask
expect "a mudança por aplicar na interna sobrevive à tampa" "853x533" "$(sleep 1; layout | tr ' ' '\n' | grep HEADLESS-1 | sed 's/.*,//')"
keys -k Escape; wait_for has_windows 1; close_app
# E também a um Manter do monitor com a tampa fechada
reset; swaymsg -q focus output HEADLESS-1; env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
lid closed; wait_for inner_off; sleep 1
# Com os controles da interna apagados, o Tab vai ao Identificar: dois para trás chegam à lista de telas, e o Down escolhe o monitor
keys -k Tab; sleep 0.3; keys -M shift -k ISO_Left_Tab -k ISO_Left_Tab -m shift; sleep 0.3; keys -k space; sleep 0.7; keys -k Down; sleep 0.3; keys -k Return; sleep 0.7; grim /out/waiting-1.png
keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5; grim /out/waiting-2.png; ask; keys -k Tab -k Return; wait_for has_windows 1; sleep 1
lid open; wait_for inner_on; sleep 1; ask
expect "a mudança que esperava a tampa sobrevive a um Manter do monitor" "853x533 682x512" "$(sleep 1; layout | tr ' ' '\n' | sed 's/.*,//' | paste -sd' ')"
keys -k Escape; wait_for has_windows 1; close_app

# E se a tampa abre com a pergunta aberta, o Manter não a guarda, mas avisa
reset; swaymsg -q focus output HEADLESS-1; env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
lid closed; wait_for inner_off; sleep 1
keys -k Tab; sleep 0.3; keys -M shift -k ISO_Left_Tab -k ISO_Left_Tab -m shift; sleep 0.3; keys -k space; sleep 0.7; keys -k Down; sleep 0.3; keys -k Return; sleep 0.7
keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5; ask
lid open; wait_for inner_on; sleep 1; keys -k Tab -k Return; wait_for has_windows 1; sleep 1
expect "a mudança que esperava a tampa e não entrou no Manter: o app avisa" "1" "$(grep -c 'the change to the laptop screen was not applied' /out/app.log)"
close_app

# A tampa abre enquanto o app ainda confere o que aplicou: cada um na sua vez
reset; lid closed; wait_layout "$outer" > /dev/null; open_app
keys -M ctrl -k Return -m ctrl; sleep 0.1; lid open; wait_for inner_on
expect "a tampa abre no meio do Aplicar: a interna acende e não pisca" "no" "$(ever_off 4)"
expect "e a pergunta aparece" "2" "$(windows)"
keys -k Escape; wait_for has_windows 1

# O Aplicar espera a vez, e a janela fecha nesse tempo: o que ele ia aplicar não fica
reset; open_app; hold_turn 3
keys -M ctrl -k Return -m ctrl; sleep 0.5; swaymsg -q '[app_id="org.swaydesktop.Displays"] kill'; wait_for has_windows 0
expect "a janela fechada antes de o Aplicar ter a vez" "$both" "$(sleep 4; layout)"

# Nada mudou com a tampa fechada: cada tela volta ao lugar exato, também fora do canto
reset; swaymsg -q "output HEADLESS-1 position -1280 0, output HEADLESS-2 position 0 0"; sleep 1; lid closed; wait_for inner_off; lid open
expect "um arranjo com um lugar negativo volta igual" "HEADLESS-1:-1280,0,1280x800 HEADLESS-2:0,0,1024x768" "$(wait_for inner_on; steady)"

# Um monitor que se desconecta cada vez que a interna apaga. O nome dele muda a cada volta, como o de uma porta que troca
reset; close_app
falls() {
  while [ ! -e /tmp/stop ]; do
    wait_for inner_off || return
    [ -e /tmp/stop ] && return
    echo off >> /tmp/offs
    swaymsg -q "output $(layout | cut -d: -f1) unplug"; wait_for inner_on; sleep 1; swaymsg -q create_output; sleep 1.5
  done
}
: > /tmp/offs; HEADLESS_DEADLINE=5 falls & lid closed
last=-1; until [ "$(wc -l < /tmp/offs)" = "$last" ]; do last=$(wc -l < /tmp/offs); [ "$last" -gt 8 ] && break; sleep 7; done
expect "o monitor que cai sempre que a interna apaga: ela para de apagar" "yes" "$( ((last >= 2 && last <= 5)) && echo yes || echo "$last vezes")"
expect "e fica acesa, com ele" "2 yes" "$(layout | wc -w) $(inner_on && echo yes)"
touch /tmp/stop; swaymsg -q reload; sleep 2.5
lid open; lid closed; sleep 2
expect "até a tampa abrir e fechar" "yes" "$(wait_for inner_off && echo yes || echo no)"
lid open; wait_for inner_on; sleep 1

# O monitor some com a pergunta aberta e a tampa fechada: o Desfazer não apaga a única tela acesa. No fim: o monitor novo tem outro nome
other=$(layout | tr ' ' '\n' | grep -v HEADLESS-1: | cut -d: -f1)
lid closed; wait_for inner_off; swaymsg -q focus output "$other"
env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
wait_for has_windows 1; sleep 1.5; keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5; ask
swaymsg -q output "$other" unplug; wait_for inner_on; sleep 0.7
expect "a pergunta continua aberta sem o monitor" "2" "$(windows)"
{ sleep 0.3; keys -k Escape; } & expect "o Desfazer sem monitor: a interna não apaga" "no" "$(ever_off 4)"
close_app
expect "nenhum aviso do GTK" "0" "$(grep -c -i 'critical\|warning' /out/app.log)"
stop_daemon
exit $failed
