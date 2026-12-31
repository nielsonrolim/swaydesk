#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa os toasts do sway-notifd num Sway headless: a captura (grim) e os cliques, com o ponteiro virtual
# (swaydesk-vpointer). Roda dentro do contêiner swaydesk-smoke:debian13, com o repositório em /repo, os
# binários em /bin e a pasta das capturas em /out:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro --group-add $(getent group render | cut -d: -f3) \
#     --device /dev/dri -v $PWD:/repo:ro -v $PWD/rust/target/debian13/release/swaydesk-notifd:/bin/swaydesk-notifd:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro -v /tmp/out:/out \
#     -v /usr/share/icons:/usr/share/icons:ro swaydesk-smoke:debian13 /repo/rust/scripts/headless-toasts.sh
#
# Para cada versão (rust e python): três toasts e a captura; o clique no corpo de um toast com a ação
# "default" a invoca e o fecha; o clique no X fecha; o clique num botão de ação. Sai com 1 se algo falhar.
# Os casos da tela bloqueada pedem outro UID (-u 64000:64000, com um passwd que o tenha; sem ele saem como SKIP).
# Os casos do X e do ponteiro parado dependem da versão do Sway: rode também numa imagem com o 1.12 e com o SwayFX,
# com IMPLS=rust se ela não tiver o que o Python pede.
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-hover.sh
# Os ids crescem: a, b, c, d (a ordem do sort numérico basta com menos de 10)
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address=1)
export DBUS_SESSION_BUS_ADDRESS
notify() { python3 /repo/rust/scripts/notify.py "$@"; }
failed=0
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
trap 'kill $keeper 2>/dev/null' EXIT
sleep 0.5

# expect DESCRIÇÃO ESPERADO OBTIDO
expect() {
  if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$3" "$2"; failed=1; fi
}

click() { /bin/swaydesk-vpointer --size 1280x720 move "$1" "$2" click sleep 200; sleep 0.6; }

# IMPLS=rust onde a imagem não tem o que o Python pede
for impl in ${IMPLS:-rust python}; do
  SWAY_NOTIFD_IMPL=$impl "$HOME/.local/bin/sway-notifd" 2>/tmp/notifd-$impl.err & daemon=$!
  for _ in $(seq $ticks); do notify list >/dev/null 2>&1 && break; sleep 0.1; done
  a=$(notify notify "Bateria fraca" "Restam <b>10%</b>. Conecte o carregador." --app Energia --critical)
  b=$(notify notify "Mensagem nova" "Um corpo comprido o bastante para quebrar em mais de uma linha e ser cortado no fim com reticências, porque passa de três linhas de texto no cartão do toast." --app Chat --actions "default,Abrir,reply,Responder,later,Depois")
  c=$(notify notify "Download concluído" "arquivo.iso" --app Navegador)
  sleep 1
  grim "/out/toasts-$impl.png"
  # O mais novo em cima (c), depois b, depois a. O corpo de c não tem "default": só sai da tela
  click 1000 50
  expect "$impl: clique no corpo sem default deixa na lista" "$a $b $c" "$(notify list | tr ' ' '\n' | sort | tr '\n' ' ' | sed 's/ $//')"
  # Agora b em cima: o corpo dele tem "default", que é invocado, e a notificação fecha
  click 1000 60
  expect "$impl: clique no corpo com default fecha" "$a $c" "$(notify list | tr ' ' '\n' | sort | tr '\n' ' ' | sed 's/ $//')"
  # Só a em cima: o X fecha
  click 1240 25
  expect "$impl: o X fecha" "$c" "$(notify list)"
  d=$(notify notify "Pergunta" "Responder agora?" --app Chat --actions "reply,Responder,later,Depois")
  sleep 0.8
  grim "/out/toasts-$impl-actions.png"
  click 1010 97
  expect "$impl: o botão de ação fecha" "$c" "$(notify list)"
  echo "$impl: daemon $(readlink /proc/$daemon/exe 2>/dev/null || echo python)"
  kill "$daemon"; wait "$daemon" 2>/dev/null
  sleep 0.5
done

# O X é um quadrado de 32 px ou mais, e um clique junto ao canto dele já fecha (só o Rust: o Python está congelado)
SWAY_NOTIFD_IMPL=rust "$HOME/.local/bin/sway-notifd" 2>/tmp/notifd-close.err & daemon=$!
for _ in $(seq $ticks); do notify list >/dev/null 2>&1 && break; sleep 0.1; done
notify notify "Bateria fraca" "Restam 10%." --app Energia --critical >/dev/null
sleep 1
read -r x y w h < <(hover_box 600 600 1240 26)
grim "/out/toasts-close-hover.png"
echo "o X do toast: ${w}x${h} em $x,$y"
expect "o X do toast é quadrado, de 32 px ou mais" "sim" "$([ "$w" = "$h" ] && [ "$w" -ge 32 ] && echo sim || echo "${w}x${h}")"
click $((x + w - 3)) $((y + 2))
expect "um clique junto ao canto do X fecha" "" "$(notify list)"
# O monitor desligado e religado: o aviso crítico, que continua na lista, volta para a tela
notify notify "Bateria fraca" "Restam 10%." --app Energia --critical >/dev/null
sleep 1
# Um ponto do cartão; a troca do fundo obriga o Sway headless a redesenhar a saída religada (e volta ao mesmo fundo,
# que aparece um pouco através do cartão)
bg() { swaymsg "output * bg #00$1000 solid_color" >/dev/null; sleep 1; }
card() { bg 2; bg 1; timeout 8 grim -t ppm -g '1000,20 1x1' - | tail -c 3 | od -An -tx1 | tr -d ' \n'; }
before=$(card)
swaymsg output HEADLESS-1 disable >/dev/null; sleep 1; swaymsg output HEADLESS-1 enable >/dev/null; sleep 2
expect "o aviso crítico volta à tela com o monitor" "$before" "$(card)"
kill "$daemon"; wait "$daemon" 2>/dev/null

# O ponteiro já parado onde o X aparece: um clique fecha, e nada chega à janela de baixo (só o Rust)
cat > /tmp/under.py <<'EOF'
import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk
window = Gtk.Window(title="under")
window.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
# O GTK pode entregar o mesmo aperto duas vezes: a hora dele é o que o distingue
window.connect("button-press-event", lambda _, event: print("press", event.time, flush=True))
window.show_all()
Gtk.main()
EOF
GDK_BACKEND=wayland python3 /tmp/under.py >> /tmp/under.log 2>&1 & under=$!
trap 'kill $keeper $under 2>/dev/null' EXIT
under_up() { swaymsg -t get_tree | grep -q '"name": "under"'; }
wait_for under_up
presses() { grep -a -o 'press [0-9]*' /tmp/under.log | sort -u | wc -l; }
swaymsg '[title=under] border none' >/dev/null

layout=1280x720
vp() { /bin/swaydesk-vpointer --size "$layout" "$@" sleep 200; sleep 0.6; }
start() {
  WAYLAND_DEBUG=client SWAY_NOTIFD_IMPL=rust "$HOME/.local/bin/sway-notifd" 2>/tmp/notifd-rest.err & daemon=$!
  for _ in $(seq $ticks); do notify list >/dev/null 2>&1 && break; sleep 0.1; done
}
stop() { kill "$daemon"; wait "$daemon" 2>/dev/null; sleep 0.3; }

# A superfície auxiliar (o contorno para o Sway 1.10 a 1.12): quantas apareceram e quantas já saíram
helper_ids() { grep -a 'get_layer_surface(.*"sway-notifd-nudge")' /tmp/notifd-rest.err | grep -o 'zwlr_layer_surface_v1[#@][0-9]*'; }
# Na ordem do registro: os ids dos objetos são reaproveitados
helpers() {
  awk '/get_layer_surface\(.*"sway-notifd-nudge"\)/ { match($0, /zwlr_layer_surface_v1[#@][0-9]+/); live[substr($0, RSTART, RLENGTH)] = 1; made++ }
    /-> zwlr_layer_surface_v1[#@][0-9]+\.destroy\(\)/ { match($0, /zwlr_layer_surface_v1[#@][0-9]+/); id = substr($0, RSTART, RLENGTH)
      if (id in live) { delete live[id]; gone++ } }
    END { print made + 0, gone + 0 }' /tmp/notifd-rest.err
}
# O que ela pede de teclado ou de espaço reservado
helper_asks() {
  local id
  for id in $(helper_ids); do
    grep -a -E -- "-> $id\.(set_keyboard_interactivity\([1-9]|set_exclusive_zone\(-?[1-9])" /tmp/notifd-rest.err
  done | wc -l
}
focused() { swaymsg -t get_tree | python3 -c 'import json,sys
def walk(n):
    if n.get("focused"): print(n.get("name"))
    for c in n["nodes"] + n["floating_nodes"]: walk(c)
walk(json.load(sys.stdin))'; }

# resting CASO X CORPO: o X fica em (X, 25)
resting() {
  start
  vp move "$2" 25
  : > /tmp/under.log
  vp click
  expect "$1: sem aviso, a janela de baixo recebe o clique" 1 "$(presses)"
  : > /tmp/under.log
  notify notify "Aviso" "$3" >/dev/null; sleep 1
  vp click
  expect "$1: um clique fecha" "" "$(notify list)"
  expect "$1: o clique não passa para a janela de baixo" 0 "$(presses)"
  expect "$1: a superfície auxiliar saiu" "1 1" "$(helpers)"
  stop
}
resting "parado" 1240 "corpo"
resting "texto longo" 1240 "Um corpo comprido o bastante para quebrar em mais de uma linha e ser cortado no fim com reticências, porque passa de três linhas de texto no cartão do toast."
swaymsg output HEADLESS-1 scale 1.5 >/dev/null; layout=853x480; sleep 1
resting "escala 1,5" 813 "corpo"
swaymsg output HEADLESS-1 scale 2 >/dev/null; layout=640x360; sleep 1
resting "escala 2" 600 "corpo"
swaymsg output HEADLESS-1 scale 1 >/dev/null
swaymsg create_output >/dev/null; swaymsg 'output HEADLESS-1 position 0 0' >/dev/null
swaymsg 'output HEADLESS-2 resolution 1280x720 position 1280 0' >/dev/null
layout=2560x720; sleep 1
swaymsg '[title=under] move container to output HEADLESS-2' >/dev/null
resting "outro monitor" 2520 "corpo"
swaymsg '[title=under] move container to output HEADLESS-1' >/dev/null
swaymsg output HEADLESS-2 unplug >/dev/null; layout=1280x720; sleep 1

# Um segundo aviso em cima do primeiro, com o ponteiro parado onde o X dele aparece
start
vp move 640 400
first=$(notify notify "Primeiro" "corpo"); sleep 1
vp move 1240 25
notify notify "Segundo" "corpo" >/dev/null; sleep 1
vp click
expect "empilhado: um clique fecha só o de cima" "$first" "$(notify list)"
expect "empilhado: a auxiliar só quando a janela aparece" "1 1" "$(helpers)"
stop

start
vp move 640 400
before=$(focused)
notify notify "Aviso" "corpo" >/dev/null; sleep 1
expect "auxiliar: o foco não muda" "$before" "$(focused)"
expect "auxiliar: sem teclado nem espaço reservado" "1 1 0" "$(helpers) $(helper_asks)"
stop

# O aviso que fecha na hora, e o monitor que sai com ele
start
vp move 640 400
notify notify "Aviso" "corpo" --timeout 1 >/dev/null; sleep 1
read -r made gone <<< "$(helpers)"
expect "aviso que fecha na hora: nenhuma auxiliar fica" "$made" "$gone"
sleep 1
notify notify "Aviso" "corpo" >/dev/null; sleep 1
read -r made2 gone <<< "$(helpers)"
expect "aviso que fecha na hora: o seguinte ainda tem a sua" "$((made + 1)) $((made + 1))" "$made2 $gone"
stop
swaymsg create_output >/dev/null; sleep 1
start
swaymsg 'focus output HEADLESS-3' >/dev/null
notify notify "Aviso" "corpo" >/dev/null; swaymsg output HEADLESS-3 unplug >/dev/null; sleep 3
read -r made gone <<< "$(helpers)"
expect "o monitor sai: nenhuma auxiliar fica" "$made" "$gone"
expect "o monitor sai: o daemon segue" "sim" "$(kill -0 $daemon 2>/dev/null && echo sim)"
: > /tmp/under.log; vp move 1240 25
notify clear; sleep 1; notify notify "Depois" "corpo" >/dev/null; sleep 1; vp click
expect "o monitor sai: o aviso seguinte fecha com um clique" "" "$(notify list)"
stop

# Muitos avisos no mesmo daemon: cada um tem a sua conferência, e nada cresce aqui nem no Sway
start
vp move 640 400
sway_pid=$(pgrep -u "$(id -u)" -x sway | head -1)
held() { echo "$(grep -c memfd /proc/$daemon/maps) $(ls /proc/$sway_pid/fd | wc -l)"; }
round() { notify notify "Aviso" "corpo" >/dev/null; sleep 0.4; notify clear; sleep 0.3; }
for n in $(seq 5); do round; done
read -r maps fds <<< "$(held)"
for n in $(seq 30); do round; done
read -r maps2 fds2 <<< "$(held)"
expect "muitos avisos: uma conferência para cada" "35 35" "$(helpers)"
echo "mapeamentos $maps -> $maps2, descritores no Sway $fds -> $fds2"
expect "muitos avisos: os mapeamentos não crescem" "sim" "$([ $((maps2 - maps)) -le 5 ] && echo sim)"
expect "muitos avisos: os descritores no Sway não crescem" "sim" "$([ $((fds2 - fds)) -le 5 ] && echo sim)"
stop

# A mesma janela auxiliar de um monitor para o outro, e o monitor dela some enquanto está escondida
swaymsg create_output >/dev/null; sleep 1
second=$(swaymsg -t get_outputs -r | python3 -c 'import json,sys; print([o["name"] for o in json.load(sys.stdin) if o["name"] != "HEADLESS-1"][-1])')
swaymsg "output $second resolution 1280x720 position 1280 0" >/dev/null; layout=2560x720; sleep 1
start
vp move 640 400; notify notify "Um" "corpo" >/dev/null; sleep 1
notify clear; sleep 0.5
vp move 2520 25; notify notify "Dois" "corpo" >/dev/null; sleep 1
vp click
expect "dois monitores: um clique fecha no segundo" "" "$(notify list)"
swaymsg "output $second unplug" >/dev/null; layout=1280x720; sleep 1
vp move 1240 25; notify notify "Três" "corpo" >/dev/null; sleep 1; vp click
expect "o monitor da auxiliar some: o aviso seguinte fecha com um clique" "" "$(notify list)"
stop

# Dois monitores saem juntos com o aviso na tela (tirar da base)
swaymsg create_output >/dev/null; swaymsg create_output >/dev/null; sleep 1
others=$(swaymsg -t get_outputs -r | python3 -c 'import json,sys; print(*[o["name"] for o in json.load(sys.stdin) if o["name"] != "HEADLESS-1"])')
start
swaymsg "focus output ${others##* }" >/dev/null
notify notify "Base" "corpo" >/dev/null; sleep 1
swaymsg "$(for o in $others; do printf 'output %s unplug; ' "$o"; done)" >/dev/null; sleep 3
read -r made gone <<< "$(helpers)"
expect "dois monitores saem juntos: nenhuma auxiliar fica" "$made" "$gone"
notify clear; sleep 1; vp move 1240 25; notify notify "Depois" "corpo" >/dev/null; sleep 1; vp click
expect "dois monitores saem juntos: o aviso seguinte fecha com um clique" "" "$(notify list)"
stop

# Todos os monitores saem juntos com o aviso na tela, logo depois de o daemon subir: ele volta com eles, também na 2ª vez
swaymsg create_output >/dev/null; sleep 1
second=$(swaymsg -t get_outputs -r | python3 -c 'import json,sys; print([o["name"] for o in json.load(sys.stdin) if o["name"] != "HEADLESS-1"][-1])')
swaymsg "output $second resolution 1280x720 position 1280 0" >/dev/null; layout=2560x720; sleep 1
for order in "HEADLESS-1 $second" "$second HEADLESS-1"; do
  start
  for time in 1 2; do
    vp move 640 400; notify notify "Volta" "corpo" --critical >/dev/null; sleep 1 # crítico: não some sozinho num computador lento
    swaymsg "output HEADLESS-1 disable; output $second disable" >/dev/null; sleep 1
    swaymsg "$(for o in $order; do printf 'output %s enable; ' "$o"; done)" >/dev/null; sleep 2
    swaymsg "output HEADLESS-1 position 0 0; output $second position 1280 0" >/dev/null; sleep 0.5
    # O aviso sai na saída em foco, e o Sway escolhe qual: um clique no X de cada monitor
    for x in 1240 2520; do vp move "$x" 25; vp click; done
    expect "todos os monitores saem e voltam ($order, vez $time): o aviso volta" "" "$(notify list)"
    notify clear; sleep 0.5
  done
  stop
done
swaymsg "output $second unplug" >/dev/null; layout=1280x720; sleep 1

# O monitor desligado e religado com o ponteiro parado no X: o aviso volta, e um clique o fecha
start
vp move 640 400
notify notify "Volta" "corpo" >/dev/null; sleep 1
vp move 1240 25
swaymsg output HEADLESS-1 disable >/dev/null; sleep 1; swaymsg output HEADLESS-1 enable >/dev/null; sleep 2
: > /tmp/under.log
vp click
expect "o monitor religa: um clique fecha" "" "$(notify list)"
expect "o monitor religa: o clique não passa para a janela de baixo" 0 "$(presses)"
stop

# Os casos com um bloqueio de mentira, um processo chamado swaylock. O host vê os processos do contêiner: com o UID da
# sua sessão, o Super e a grade dela o tomariam por um bloqueio. Só rodam com outro (o run-all-tests usa o 64000)
if [ "$(id -u)" != 64000 ]; then
  echo "SKIP    tela bloqueada: rode com -u 64000:64000"
  exit "$failed"
fi
cp "$(command -v sleep)" /tmp/swaylock
locker=
trap 'kill $keeper $under $locker 2>/dev/null' EXIT
# Com a tela bloqueada, a auxiliar não aparece
/tmp/swaylock 600 & locker=$!
start
notify notify "Aviso" "corpo" >/dev/null; sleep 1
expect "tela bloqueada: sem auxiliar" "0 0" "$(helpers)"
stop
kill $locker
# O bloqueio que começa com a auxiliar no ar: ela sai do mesmo jeito
start
notify notify "Aviso" "corpo" >/dev/null
for _ in $(seq $ticks); do [ "$(helpers)" != "0 0" ] && break; sleep 0.01; done
/tmp/swaylock 600 & locker=$!; sleep 3
expect "o bloqueio começa junto: a auxiliar sai" "1 1" "$(helpers)"
stop
kill $locker
exit "$failed"
