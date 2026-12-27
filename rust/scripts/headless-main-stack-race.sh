#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# O swaydesk-main-stack com o usuário mexendo numa janela entre a leitura da árvore e o lote, dentro do swaydesk-smoke:debian13:
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-main-stack:/bin/swaydesk-main-stack:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-main-stack-race.sh
# O componente fala com o Sway por um intermediário (abaixo), que faz o gesto logo antes de entregar o lote: a corrida, que
# no uso é rara, acontece sempre. Sem argumento, roda tudo; com um dos grupos, só ele: `cases`, os casos escolhidos, e os da
# matriz, um por gesto (cada posição na pilha, de 2 a 5 janelas, com a pilha normal e em abas). Sai com 1 se algo falhar.
groups="cases sent follow floating scratchpad closed"
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\noutput HEADLESS-2 resolution 1280x720\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
failed=0
# proxy REAL FALSO: repassa o IPC; com /tmp/gesture, faz o que ele diz logo antes do próximo lote que remonta uma área
cat > /tmp/proxy.py <<'PY'
import os, socket, struct, subprocess, sys, threading
real, fake = sys.argv[1:]
def message(s):
    def read(n):
        data = b""
        while len(data) < n:
            part = s.recv(n - len(data))
            if not part:
                raise EOFError
            data += part
        return data
    header = read(14)
    length, kind = struct.unpack("=II", header[6:])
    return header, kind, read(length)
def pump(a, b, commands):
    try:
        while True:
            header, kind, payload = message(a)
            if commands and kind == 0 and b"__main_stack" in payload and os.path.exists("/tmp/gesture"):
                gesture = open("/tmp/gesture").read()
                os.rename("/tmp/gesture", "/tmp/gesture.done")
                subprocess.run(["swaymsg", "-s", real, gesture], stdout=subprocess.DEVNULL)
            b.sendall(header + payload)
    except (EOFError, OSError):
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
server = socket.socket(socket.AF_UNIX)
server.bind(fake)
server.listen()
while True:
    ours, _ = server.accept()
    sway = socket.socket(socket.AF_UNIX)
    sway.connect(real)
    threading.Thread(target=pump, args=(ours, sway, True), daemon=True).start()
    threading.Thread(target=pump, args=(sway, ours, False), daemon=True).start()
PY
python3 /tmp/proxy.py "$SWAYSOCK" /tmp/fake.sock &
until [ -S /tmp/fake.sock ]; do sleep 0.1; done
SWAYSOCK=/tmp/fake.sock swaydesk-main-stack 2>/tmp/main-stack.log &
# Aonde leva a ordem de uso (as listas `focus`), se não é à janela com o foco: nada, se está certa
export USED='
def used(root):
    node = root
    while node:
        last, node = node, next((c for c in node["nodes"] + node["floating_nodes"] if c["id"] in node["focus"][:1]), None)
    def focused(n): return n["focused"] and n["type"] != "workspace" or any(map(focused, n["nodes"] + n["floating_nodes"]))
    return "" if last["focused"] or not focused(root) else " (a ordem de uso leva a %s)" % last["name"]
'
# O que há em cada área ("1=splith(C splitv(B A))"), as flutuantes entre colchetes, e a janela com o foco
state() {
  swaymsg -t get_tree | python3 -c '
import json, os, sys
def s(n):
    return n["name"] if not n["nodes"] else n["layout"] + "(" + " ".join(map(s, n["nodes"])) + ")"
def leaves(n): return sum(map(leaves, n["nodes"])) if n["nodes"] else 1
def alone(n): return alone(n["nodes"][0]) if n["nodes"] else n["name"]
found, focus = [], ["-"]
def walk(n):
    if n["focused"] and n["type"] != "workspace": focus[0] = n["name"] or "contêiner"
    if n["type"] == "workspace":
        name = {"__i3_scratch": "guardadas"}.get(n["name"], n["name"])
        text = s(n) if n["nodes"] else ""
        if n["layout"] == "splitv" and [c["layout"] for c in n["nodes"]] == ["splith"]: text = s(n["nodes"][0])
        # Uma janela só: os contêineres em volta dela, que sobram, não se veem
        if n["nodes"] and leaves(n) == 1: text = alone(n)
        text += "".join("[%s]" % f["name"] for f in n["floating_nodes"])
        if text: found.append("%s=%s" % (name, text))
    for c in n["nodes"] + n["floating_nodes"]: walk(c)
root = json.load(sys.stdin)
walk(root)
exec(os.environ["USED"])
print(", ".join(sorted(found)), "foco", focus[0] + used(root))'
}
open_window() {
  python3 - "$1" <<'PY' &
import sys
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
w = Gtk.Window(title=sys.argv[1])
w.connect("destroy", Gtk.main_quit)
w.show_all()
Gtk.main()
PY
  local n=$ticks
  while ((n-- > 0)); do swaymsg -t get_tree | grep -q "\"name\": \"$1\"" && return; sleep 0.1; done
}
settled() { local n=50; while ((n-- > 0)); do [ "$(state)" = "$1" ] && break; sleep 0.1; done; sleep 0.7; }
# race O-QUE GESTO ESPERADO [ANTES] [PROVOCA]: com C (principal), B e A na área 1 e Z na 2, abre N (ou faz PROVOCA) e faz o
# gesto antes do lote que isso causa
race() {
  swaymsg -q "workspace 2; workspace 1"
  for w in A B C; do open_window $w; sleep 0.3; done
  local start="1=splith(C splitv(B A)), 2=Z foco C"
  settled "$start"
  [ "$(state)" = "$start" ] || { echo "FALHOU  $1: começo \"$(state)\""; failed=1; }
  [ -z "${4:-}" ] || { swaymsg -q "$4"; sleep 0.7; }
  rm -f /tmp/gesture.done; echo "$2" > /tmp/gesture.new; mv /tmp/gesture.new /tmp/gesture
  if [ -z "${5:-}" ]; then open_window N; else swaymsg -q "$5"; fi
  settled "$3"
  if [ ! -e /tmp/gesture.done ]; then echo "FALHOU  $1: nenhum lote"; failed=1
  elif [ "$(state)" = "$3" ]; then echo "ok      $1"
  else echo "FALHOU  $1: obtido \"$(state)\", esperado \"$3\""; failed=1; fi
  rm -f /tmp/gesture
  swaymsg -q '[title="^[ABCN]$"] kill'
  sleep 0.7
}
swaymsg -q "focus output HEADLESS-2, workspace 2"
open_window Z
swaymsg -q "focus output HEADLESS-1, workspace 1"
sleep 0.5
wanted=${1:-$groups}
cases() {
race "a nova, enviada à outra área, fica lá" '[title="^N$"] move container to workspace 2' "1=splith(C splitv(B A)), 2=splith(N splitv(Z)) foco C"
race "a principal de antes também" '[title="^C$"] move container to workspace 2' "1=splith(N splitv(B A)), 2=splith(C splitv(Z)) foco N"
race "a do meio da pilha também" '[title="^B$"] move container to workspace 2' "1=splith(N splitv(C A)), 2=splith(B splitv(Z)) foco N"
race "a última da pilha também" '[title="^A$"] move container to workspace 2' "1=splith(N splitv(C B)), 2=splith(A splitv(Z)) foco N"
race "a que ficou flutuante continua assim, na mesma área" '[title="^B$"] floating enable' "1=splith(N splitv(C A))[B], 2=Z foco N"
race "a guardada continua guardada" '[title="^B$"] move scratchpad' "1=splith(N splitv(C A)), 2=Z, guardadas=[B] foco N"
race "a fechada não prende as outras" '[title="^C$"] kill' "1=splith(N splitv(B A)), 2=Z foco N"
race "a pilha em abas perde a enviada" '[title="^B$"] move container to workspace 2' "1=splith(N tabbed(C A)), 2=splith(B splitv(Z)) foco N" '[title="^B$"] layout tabbed'
race "a nova enviada não deixa tudo numa aba só" '[title="^N$"] move container to workspace 2' "1=splith(C tabbed(B A)), 2=splith(N splitv(Z)) foco C" '[title="^B$"] layout tabbed'
# Com a janela em uso na pilha, é ela que não sai da área durante o lote
race "a em uso, na pilha, enviada quando a principal fecha" '[title="^A$"] move container to workspace 2' "1=B, 2=splith(A splitv(Z)) foco B" '[title="^A$"] focus' '[title="^C$"] kill'
race "a outra, com a em uso na pilha" '[title="^B$"] move container to workspace 2' "1=A, 2=splith(B splitv(Z)) foco A" '[title="^A$"] focus' '[title="^C$"] kill'
race "nada sai, com a em uso no fim da pilha" 'nop' "1=splith(B splitv(A)), 2=Z foco A" '[title="^A$"] focus' '[title="^C$"] kill'
race "a em uso no fim da pilha fica, sem a do meio" '[title="^B$"] move container to workspace 2' "1=splith(C splitv(A)), 2=splith(B splitv(Z)) foco A" '[title="^A$"] focus' '[title="^A$"] move up; [title="^C$"] move down'
}
# A matriz abre muitas janelas: um processo só, que abre uma por linha recebida
mkfifo /tmp/open
python3 - <<'PY' &
import threading
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
def read():
    while True:
        for line in open("/tmp/open"):
            GLib.idle_add(lambda name: Gtk.Window(title=name).show_all(), line.strip())
threading.Thread(target=read, daemon=True).start()
Gtk.main()
PY
quick() { echo "$1" > /tmp/open; local n=100; while ((n-- > 0)); do swaymsg -t get_tree | grep -q "\"name\": \"$1\"" && return; sleep 0.03; done; }
# A área 1 em poucas letras: `N|t:C B` é a principal N e a pilha em abas C e B; uma pilha de uma janela não diz o layout
brief() {
  swaymsg -t get_tree | python3 -c '
import json, os, sys
def leaves(n): return [x for c in n["nodes"] for x in leaves(c)] if n["nodes"] else [n["name"]]
def walk(n, ws):
    if n["type"] == "workspace":
        ws = n["name"]
        if ws == "__main_stack": print("PRESA", *leaves(n))
        if ws == "1" and n["nodes"]:
            a = n["nodes"]
            while len(a) == 1 and a[0]["nodes"] and (n["layout"] == "splitv" and a[0]["layout"] == "splith" or len(leaves(n)) == 1): a = a[0]["nodes"]
            if len(a) == 1 and not a[0]["nodes"]: print(a[0]["name"])
            elif len(a) == 2 and len(leaves(a[0])) == 1 and a[1]["nodes"] and all(not c["nodes"] for c in a[1]["nodes"]):
                kind = "" if len(a[1]["nodes"]) == 1 else {"splitv": "v:", "tabbed": "t:"}.get(a[1]["layout"], "?:")
                print(leaves(a[0])[0] + "|" + kind + " ".join(c["name"] for c in a[1]["nodes"]))
            else: print("DESARRUMADA", json.dumps([c["name"] or c["layout"] + str(leaves(c)) for c in a]))
    if n["name"] == sys.argv[1]: place.append(ws + ("f" if n["type"] == "floating_con" else ""))
    for c in n["nodes"] + n["floating_nodes"]: walk(c, ws)
place = []
root = json.load(sys.stdin)
walk(root, None)
exec(os.environ["USED"])
print("em", (" ".join(place) or "lugar nenhum") + used(root))' "$1" | paste -sd " "
}
reach() { local n=60; while ((n-- > 0)); do [ "$(brief "$1")" = "$2" ] && break; sleep 0.05; done; sleep 0.4; [ "$(brief "$1")" = "$2" ]; }
# shown v|t JANELAS...: como `brief` diz a arrumação delas
shown() { local k=$1 m=${2:-}; shift 2; case $# in 0) echo "$m" ;; 1) echo "$m|$1" ;; *) echo "$m|$k:$*" ;; esac; }
matrix() {
  local gesture=$1 count kind victim at command place order rest start after i
  for kind in v t; do for count in 2 3 4 5; do
    # Da principal à última da pilha; a nova é a N
    order=(); for ((i = count; i > 0; i--)); do order+=("W$i"); done
    for at in new $(seq 0 $((count - 1))); do
      if [ "$at" = new ]; then victim=N; else victim=${order[at]}; fi
      case $gesture in
        sent) command="move container to workspace 2" place=2 ;;
        follow) command="move container to workspace 3; workspace 3" place=3 ;;
        floating) command="floating enable" place=1f ;;
        scratchpad) command="move scratchpad" place=__i3_scratchf ;;
        closed) command=kill place="lugar nenhum" ;;
      esac
      swaymsg -q "workspace 1"
      for ((i = 1; i <= count; i++)); do quick "W$i"; sleep 0.12; done
      start="$(shown v "${order[@]}") em 1"
      if ! reach W1 "$start"; then echo "FALHOU  $gesture $kind$count $victim: começo \"$(brief W1)\""; failed=1; fi
      [ $kind = v ] || { swaymsg -q '[title="^W1$"] layout tabbed'; sleep 0.6; }
      rm -f /tmp/gesture.done; echo "[title=\"^$victim\$\"] $command" > /tmp/gesture.new; mv /tmp/gesture.new /tmp/gesture
      quick N
      rest=(); for i in N "${order[@]}"; do [ "$i" = "$victim" ] || rest+=("$i"); done
      i=100; while [ ! -e /tmp/gesture.done ] && ((i-- > 0)); do sleep 0.05; done
      # Seguida, a área 1 ficou escondida: ela se arruma quando volta
      [ $gesture != follow ] || { sleep 0.3; swaymsg -q "workspace 1"; }
      after="$(shown $kind "${rest[@]}") em $place"
      if [ ! -e /tmp/gesture.done ]; then echo "FALHOU  $gesture $kind$count $victim: nenhum lote"; failed=1
      elif ! reach $victim "$after"; then echo "FALHOU  $gesture $kind$count $victim: obtido \"$(brief $victim)\", esperado \"$after\""; failed=1
      else
        # E a área segue arrumada com a próxima janela
        quick P
        after="$(shown $kind P "${rest[@]}") em 1"
        if reach P "$after"; then echo "ok      $gesture $kind$count $victim"
        else echo "FALHOU  $gesture $kind$count $victim, e outra janela: obtido \"$(brief P)\", esperado \"$after\""; failed=1; fi
      fi
      rm -f /tmp/gesture
      swaymsg -q '[title="^(N|P|W[0-9])$"] kill'
      i=60; while ((i-- > 0)) && swaymsg -t get_tree | grep -qE '"name": "(N|P|W[0-9])"'; do sleep 0.05; done
      # O componente lê a área vazia, e esquece a pilha em abas
      sleep 0.5
    done
  done; done
}
for group in $wanted; do
  if [ "$group" = cases ]; then cases; else matrix "$group"; fi
done
swaymsg exit
exit $failed
