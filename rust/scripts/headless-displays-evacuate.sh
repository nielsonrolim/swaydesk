#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# O foco antes de desligar uma tela (swaydesk-displays): quando a área em uso está vazia ou só tem janelas fixas e vai
# sair, o Sway pode usar memória já liberada e cair ao religar. A glibc estraga a memória liberada (GLIBC_TUNABLES),
# então sem o foco mudado a queda é quase certa. Roda dentro do contêiner swaydesk-smoke:debian13:
#
#   docker run --rm --memory 2g --memory-swap 2g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-displays:/bin/swaydesk-displays:ro \
#     -v /tmp/out:/out swaydesk-smoke:debian13 /repo/rust/scripts/headless-displays-evacuate.sh
#
# Um Sway novo em cada rodada: o `apply` desliga a HEADLESS-1, ela é religada, e o Sway tem de estar de pé. As rodadas:
#   sticky  o foco numa fixa sozinha, tela cheia na outra tela
#   local   o mesmo, desligando por uma linha do 99-local.conf
#   empty   a fixa acompanhou a pessoa para uma área vazia, que tem o foco
#   hidden  a tela cheia está numa área escondida da tela que sai
#   three   três telas, e a da tela cheia também sai
#   lock    o caso sticky com a tela bloqueada
#   free    nenhuma tela cheia: o foco volta à fixa
#   pipfull a própria fixa em tela cheia: nada é mexido
#   fsempty a fixa em tela cheia acompanhou a pessoa para uma área vazia, que tem o foco (a outra tela também cheia)
#   fsplain o mesmo, com uma janela comum na outra tela
#   lockfree o caso free com a tela bloqueada: desbloqueada, o foco está na fixa
#   plain   uma janela comum com o foco: ele não é mexido
# Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x800 position 0 0\noutput HEADLESS-2 resolution 1024x768 position 1280 0\n' > /tmp/sway.conf
printf 'output HEADLESS-3 resolution 1024x768 position 2304 0\n' >> /tmp/sway.conf
failed=0
expect() {
  if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$3" "$2"; failed=1; fi
}
WIN='import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
GLib.set_prgname(sys.argv[1])
w = Gtk.Window(); w.connect("destroy", Gtk.main_quit); w.show(); Gtk.main()'
window() {  # abre a janela $1 e espera o Sway tê-la
  GDK_BACKEND=wayland python3 -c "$WIN" "$1" 2>/dev/null &
  for _ in $(seq $ticks); do swaymsg -r -t get_tree | grep -q "\"$1\"" && return; sleep 0.1; done
}
query() { swaymsg -r -t "$1" 2>/dev/null | python3 -c "import json,sys
$2"; }
active() { query get_outputs "print(' '.join(sorted(o['name'] for o in json.load(sys.stdin) if o['active'])))"; }
focused() { query get_tree "def find(n):
    if n.get('focused'): return n.get('app_id') or n.get('name')
    for c in n['nodes'] + n['floating_nodes']:
        found = find(c)
        if found: return found
print(find(json.load(sys.stdin)))"; }

for round in sticky1 sticky2 local1 local2 empty1 empty2 hidden1 hidden2 three1 three2 lock1 lock2 free1 pipfull1 fsempty1 fsempty2 fsplain1 lockfree1 plain1; do
  kind=${round%?}
  # Com três telas, a tela cheia fica na HEADLESS-3, que o perfil também desliga; a HEADLESS-2 fica
  screens=2 video=HEADLESS-2 off=HEADLESS-1 left=HEADLESS-2
  [[ $kind != three ]] || { screens=3 video=HEADLESS-3 off=HEADLESS-1,HEADLESS-3; }
  unset SWAYSOCK WAYLAND_DISPLAY  # o Sway usaria o socket da rodada anterior
  export HOME=/tmp/$round XDG_RUNTIME_DIR=/tmp/xdg-$round
  mkdir -p "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
  WLR_HEADLESS_OUTPUTS=$screens GLIBC_TUNABLES=glibc.malloc.tcache_count=0:glibc.malloc.perturb=165 sway -c /tmp/sway.conf > /out/sway-$round.log 2>&1 &
  compositor=$!
  wait_sway
  export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
  [[ $kind != local ]] || {
    mkdir -p "$HOME/.config/sway/config.d"; echo 'output HEADLESS-1 disable' > "$HOME/.config/sway/config.d/99-local.conf"; off=; }
  python3 - "$HOME/.config/swaydesk/displays.json" "$off" <<'EOF'
import json, subprocess, sys
outputs = json.loads(subprocess.run(["swaymsg", "-r", "-t", "get_outputs"], capture_output=True, text=True).stdout)
key = lambda o: " ".join(o[k] or "Unknown" for k in ("make", "model", "serial"))
keys = [key(o) for o in outputs]
profile = {key(o) + ("#" + o["name"] if keys.count(key(o)) > 1 else ""):
           {"enabled": o["name"] not in sys.argv[2].split(","), "position": [o["rect"]["x"], 0], "scale": 1.0, "transform": "normal",
            "adaptive_sync": False} for o in outputs}
json.dump({"version": 1, "profiles": [{"outputs": profile}]}, open(sys.argv[1], "w"))
EOF
  expected=pip
  if [[ $kind == hidden ]]; then
    swaymsg -q 'focus output HEADLESS-2; workspace "11"'; window other
    swaymsg -q 'focus output HEADLESS-1; workspace "1"'; window video; swaymsg -q 'fullscreen enable'; swaymsg -q 'workspace "2"'
  else
    swaymsg -q "focus output $video; workspace \"11\""; window video; [[ $kind == free || $kind == lockfree || $kind == fsplain ]] || swaymsg -q 'fullscreen enable'
    swaymsg -q 'focus output HEADLESS-1; workspace "1"'
  fi
  if [[ $kind == plain ]]; then
    window editor; expected=editor
  else
    window pip; swaymsg -q 'floating enable, sticky enable'; swaymsg -q '[app_id="^pip$"] focus'
  fi
  [[ $kind != pipfull ]] || swaymsg -q 'fullscreen enable'
  [[ $kind != empty ]] || { swaymsg -q 'workspace "2"'; expected=2; }
  [[ $kind != fs* ]] || {
    swaymsg -q 'fullscreen enable; focus output HEADLESS-2'; swaymsg -q 'workspace "4" output HEADLESS-1'; swaymsg -q 'workspace "4"'; expected=4; }
  sleep 0.3
  expect "$round: o foco antes" "$expected" "$(focused)"
  if [[ $kind == lock* ]]; then swaylock -c 000000 2>/dev/null & locker=$!; sleep 1.5; fi
  /bin/swaydesk-displays apply 2>>/out/apply.log
  expect "$round: o apply desligou a tela" "$left" "$(active)"
  case $kind in
    sticky | local | empty | lock) expect "$round: o foco foi para a tela cheia" video "$(focused)" ;;
    plain) expect "$round: o foco continua na janela" editor "$(focused)" ;;
    hidden | free | pipfull) expect "$round: o foco voltou à fixa" pip "$(focused)" ;;
    fs*) expect "$round: o foco foi para a fixa em tela cheia" pip "$(focused)" ;;
  esac
  swaymsg -q 'output HEADLESS-1 enable'; sleep 1
  expect "$round: o Sway continua de pé ao religar" "HEADLESS-1 $left" "$(active)"
  # O USR1 desbloqueia o swaylock (um kill deixaria a sessão bloqueada, sem foco nenhum na árvore)
  [[ $kind != lock* ]] || { kill -USR1 $locker 2>/dev/null; wait $locker 2>/dev/null; sleep 0.5; }
  [[ $kind != lockfree ]] || expect "$round: desbloqueada, o foco está na fixa" pip "$(focused)"
  kill $compositor 2>/dev/null; wait $compositor 2>/dev/null; pkill -u "$(id -u)" -f '^python3 -c import sys, gi' ; sleep 0.3
done
exit $failed
