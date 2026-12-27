#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Testa o "principal e pilha" (swaydesk-main-stack) num Sway headless, dentro do contêiner swaydesk-smoke:debian13:
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-main-stack:/bin/swaydesk-main-stack:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-main-stack.sh
# Abre janelas de teste e confere a forma da árvore: a nova é a principal, a largura fica, abas na pilha ficam,
# um split na principal pausa a área. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
failed=0
# A forma da área 1: "splith(C splitv(B A))"; e a largura do primeiro filho
shape() {
  swaymsg -t get_tree | python3 -c '
import json, os, sys
def s(n):
    return n["name"] if not n["nodes"] else n["layout"] + "(" + " ".join(map(s, n["nodes"])) + ")"
def walk(n):
    if n["type"] == "workspace" and n["name"] == os.environ.get("WS", "1"):
        # Depois de um `move down` a área fica em splitv, com a arrumação num splith que a ocupa: é a mesma tela
        if n["layout"] == "splitv" and [c["layout"] for c in n["nodes"]] == ["splith"]:
            n = n["nodes"][0]
        print(n["nodes"][0]["rect"]["width"] if sys.argv[1:] else s(n) if n["nodes"] else "")
    elif n["name"] != "__i3":
        for c in n["nodes"]: walk(c)
walk(json.load(sys.stdin))' "$@"
}
is() { [ "$(shape)" = "$1" ]; }
expect() {
  local n=50
  while ((n-- > 0)); do is "$2" && break; sleep 0.1; done
  # assentada: meio segundo depois, a mesma forma (nada de laço com os próprios movimentos)
  sleep 0.5
  if is "$2"; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$(shape)" "$2"; failed=1; fi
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
on() { swaymsg -q "[title=\"^$1\$\"] $2"; }

# A ordem de foco, como o swaydesk-switcher a vê: a cada window::focus, a janela vai para a frente
mru() {
  python3 - <<'PY'
import json
order = []
for line in open("/tmp/events"):
    event = json.loads(line)
    name = event["container"]["name"]
    if event["change"] in ("focus", "close"):
        order = [w for w in order if w != name]
    if event["change"] == "focus":
        order.insert(0, name)
print(" ".join(order))
PY
}
swaymsg -r -t subscribe -m '["window"]' > /tmp/events &
events=$!
open_window A
open_window B
swaydesk-main-stack 2>/tmp/main-stack.log &
first=$!
expect "ao iniciar, a árvore vira principal e pilha" "splith(A splitv(B))"
open_window C
expect "a janela nova vira a principal" "splith(C splitv(A B))"
on C "resize set width 800 px"
on A focus
open_window D
sleep 1
if [ "$(mru)" = "D A C B" ]; then echo "ok      a ordem de foco fica (Alt+Tab)"; else echo "FALHOU  ordem de foco: $(mru)"; failed=1; fi
kill $events
# De cada janela com um dos nomes pedidos, `id urgente`
windows() {
  swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n):
    if n.get("name") in sys.argv[1:]:
        print(n["id"], n["urgent"])
    for c in n["nodes"] + n["floating_nodes"]:
        walk(c)
walk(json.load(sys.stdin))' "$@"
}
urgent() { windows "$1" | cut -d' ' -f2; }
on B "urgent enable"
open_window U
sleep 1
if [ "$(urgent B)" = True ]; then echo "ok      a marca de urgente fica"; else echo "FALHOU  a marca de urgente se perdeu"; failed=1; fi
on B "urgent disable"
on U kill
sleep 1
# Janelas presas no workspace de passagem (um lote abortado) voltam, na mesma ordem
before=$(shape)
swaymsg -q "$(windows B C | while read -r id _; do printf '[con_id=%s] move container to workspace __main_stack;' "$id"; done)"
sleep 2
expect "presas no workspace de passagem: voltam" "$before"
expect "nova com o foco na pilha: principal também" "splith(D splitv(C A B))"
if [ "$(shape width)" = 800 ]; then echo "ok      a largura da principal fica"; else echo "FALHOU  largura: $(shape width)"; failed=1; fi
on D kill
expect "fechada a principal, sobe a primeira da pilha" "splith(C splitv(A B))"
on A "move left"
expect "move left numa janela da pilha: vira a principal" "splith(A splitv(C B))"
on A "move right"
expect "move right na principal: troca com a primeira da pilha" "splith(C splitv(A B))"
on B "move up"
expect "move up na pilha: sobe" "splith(C splitv(B A))"
on B "move down"
expect "move down na pilha: desce" "splith(C splitv(A B))"
on B "move right"
expect "move right na pilha: volta" "splith(C splitv(A B))"
on C "move down"
expect "move down na principal: volta" "splith(C splitv(A B))"
# `layout` não emite evento: só a releitura armada o vê
on A "layout splith"
expect "pilha posta lado a lado sem evento: a releitura desfaz" "splith(C splitv(A B))"
on A "layout tabbed"
expect "abas na pilha ficam" "splith(C tabbed(A B))"
# Nas abas, `move left` troca de aba; a primeira aba sai da pilha e vira a principal
on B "move left"
expect "move left numa aba que não é a primeira: troca as abas" "splith(C tabbed(B A))"
on B "move left"
expect "move left na primeira aba: vira a principal" "splith(B tabbed(C A))"
on C "move left"
expect "e a anterior volta a principal" "splith(C tabbed(B A))"
on A "move left"
expect "abas na ordem de antes" "splith(C tabbed(A B))"
# A forma que o arrasto da principal para a divisa deixa (Sway 1.12): a pilha à esquerda e a principal à direita
stack=$(swaymsg -t get_tree | python3 -c 'import json, sys
def walk(n):
    if n["layout"] == "tabbed" and n["type"] == "con": print(n["id"])
    for c in n["nodes"]: walk(c)
walk(json.load(sys.stdin))')
on C "swap container with con_id $stack"
expect "principal depois da pilha: troca com a primeira dela" "splith(A tabbed(C B))"
on C "move left"
expect "e volta" "splith(C tabbed(A B))"
open_window E
expect "e continuam com uma janela nova" "splith(E tabbed(C A B))"
on E "focus"
on E splitv
open_window F
expect "split na principal pausa a área" "splith(splitv(E F) tabbed(C A B))"
on F kill
expect "desfeito, segue como estava" "splith(splitv(E) tabbed(C A B))"
open_window G
expect "com o split de uma janela, a nova ainda pausa" "splith(splitv(E G) tabbed(C A B))"
# Uma janela só na pilha: a tecla é que diz para onde
swaymsg -q '[title=".*"] kill'
sleep 0.5
swaymsg -q 'bindsym Mod4+h move left, bindsym Mod4+l move right'
open_window H
open_window I
expect "duas janelas" "splith(I splitv(H))"
on H focus
wtype -M logo -k l -m logo
expect "tecla de move right na única da pilha: volta" "splith(I splitv(H))"
wtype -M logo -k h -m logo
expect "tecla de move left na única da pilha: vira a principal" "splith(H splitv(I))"
# Levada a uma área escondida, a janela vira a principal quando a área aparece
swaymsg -q workspace 2
open_window J
on J "move container to workspace 1"
swaymsg -q workspace 1
expect "vinda de outra área: principal ao mostrar" "splith(J splitv(H I))"
ended() {
  local rc; wait "$component"; rc=$?
  if [ $rc = "$2" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: saiu com %s, esperado %s\n' "$1" $rc "$2"; failed=1; fi
}
SWAYSOCK=/nao-existe swaydesk-main-stack 2>>/tmp/main-stack.log &
component=$!
ended "sem Sway ao iniciar, falha" 1
# Duas saídas: um lote numa não leva o foco que está na outra
focus() {
  swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n, ws):
    if n["type"] == "workspace":
        ws = n["name"]
    if n["focused"]:
        print(ws, n["name"] if n["type"] != "workspace" else "-")
    for c in n["nodes"] + n["floating_nodes"]:
        walk(c, ws)
walk(json.load(sys.stdin), None)'
}
focused() {
  sleep 1.5
  if [ "$(focus)" = "$2" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: foco em "%s", esperado "%s"\n' "$1" "$(focus)" "$2"; failed=1; fi
}
swaymsg -q create_output
swaymsg -q workspace 5
open_window V
open_window W
swaymsg -q "move workspace to output HEADLESS-2"
swaymsg -q "focus output HEADLESS-1, workspace 6"
open_window Y
swaymsg -q "move container to workspace 5"
focused "enviar a única janela ao outro monitor não leva o foco junto" "6 -"
# A área do monitor sem o foco também é refeita: ir para ela depois leva à janela usada por último, e não à área
# (o Sway põe o foco na área quando um lote tira todas as janelas dela). Os nomes são os das áreas por monitor
left() { swaymsg -q "focus output HEADLESS-1"; }
right() { swaymsg -q "focus output HEADLESS-2"; }
left; swaymsg -q "workspace 13:3"
open_window Q1
open_window Q2
open_window Q3
sleep 0.5
on Q1 "focus"
right; swaymsg -q "workspace 14:4"
open_window Z
on Q3 kill
focused "fechar a principal no outro monitor não mexe no foco daqui" "14:4 Z"
WS=13:3 expect "e a área de lá se arruma" "splith(Q2 splitv(Q1))"
left
focused "e lá o foco segue na janela usada por último" "13:3 Q1"
right
open_window Q4
swaymsg -q "move container to output left"
focused "levar uma janela ao outro monitor não leva o foco junto" "14:4 Z"
left
focused "e lá o foco é da que chegou" "13:3 Q4"
WS=13:3 expect "a que chegou é a principal" "splith(Q4 splitv(Q2 Q1))"
# A usada por último é a que sobe a principal, de dentro da pilha
on Q2 "focus"
right
: > /tmp/events
swaymsg -r -t subscribe -m '["window"]' > /tmp/events &
events=$!
sleep 0.5
on Q4 kill
focused "a mantida sobe a principal sem mexer no foco daqui" "14:4 Z"
kill $events
# Sem foco nenhum mudado, o ponteiro também não sai do lugar (o Sway só o leva junto com o foco)
if [ -z "$(mru)" ]; then echo "ok      nenhum aviso de foco"; else echo "FALHOU  focos durante o lote: $(mru)"; failed=1; fi
left
focused "e fica com o foco" "13:3 Q2"
WS=13:3 expect "principal Q2" "splith(Q2 splitv(Q1))"
# Uma área em splitv (depois de um move down na principal)
on Q2 "move down"
sleep 1
right
open_window Q7
swaymsg -q "move container to output left"
sleep 1.5
left
focused "numa área em splitv também" "13:3 Q7"
WS=13:3 expect "e arrumada" "splith(Q7 splitv(Q2 Q1))"
on Q7 kill
sleep 1
open_window Q4
open_window Q5
# Arrumada antes da tecla: a meio caminho, `layout` pega o contêiner de fora, e a área pausa
WS=13:3 expect "Q5 na principal" "splith(Q5 splitv(Q4 Q2 Q1))"
on Q2 "focus"
swaymsg -q layout tabbed
sleep 1
right
open_window Q6
swaymsg -q "move container to output left"
sleep 1.5
left
focused "com a pilha em abas também" "13:3 Q6"
WS=13:3 expect "as abas ficam" "splith(Q6 tabbed(Q5 Q4 Q2 Q1))"
# Uma aba usada por último, que continua na pilha: a chegada é por lote, sem o foco nela
on Q4 "focus"
right
on Q6 kill
sleep 1.5
left
focused "a aba usada por último" "13:3 Q4"
on Q1 "floating enable"
on Q1 "focus"
right
on Q5 kill
sleep 1.5
left
focused "a flutuante usada por último fica com o foco" "13:3 Q1"
right
swaymsg -q '[title="^(Q[0-9]|Z)$"] kill'
sleep 0.5
left
# A última das abas usada por último e a principal fechada: a área não fica aninhada numa aba sem principal
for n in T1 T2 T3 T4; do open_window "$n"; done
WS=13:3 expect "quatro janelas" "splith(T4 splitv(T3 T2 T1))"
on T3 "focus"
swaymsg -q layout tabbed
sleep 1
on T1 "focus"
right
on T4 kill
sleep 1.5
left
focused "a última aba usada por último" "13:3 T1"
WS=13:3 expect "a principal volta a ser uma janela fora das abas" "splith(T3 tabbed(T2 T1))"
right
swaymsg -q '[title="^T[0-9]$"] kill'
sleep 0.5
left
# O Alt+Tab depois de abrir a partir de uma flutuante volta a ela
: > /tmp/events
swaymsg -r -t subscribe -m '["window"]' > /tmp/events &
events=$!
sleep 0.5
swaymsg -q workspace 7
open_window K
open_window L
open_window M
swaymsg -q floating enable
open_window N
sleep 1.5
if [ "$(mru | cut -d' ' -f1-2)" = "N M" ]; then echo "ok      o Alt+Tab volta à flutuante"; else echo "FALHOU  ordem de foco: $(mru)"; failed=1; fi
kill $events
# Uma flutuante antiga e urgente, que não é a janela anterior: abrir outra não passa por ela
swaymsg -q workspace 9
open_window M1
on M1 "floating enable"
open_window M2
open_window M3
sleep 0.5
on M1 "urgent enable"
: > /tmp/events
swaymsg -r -t subscribe -m '["window"]' > /tmp/events &
events=$!
sleep 0.5
open_window M4
sleep 1.5
if [ "$(mru)" = "M4" ] && [ "$(urgent M1)" = True ]; then echo "ok      a flutuante antiga não recebe o foco nem perde a urgência"; else echo "FALHOU  flutuante antiga: focos \"$(mru)\", urgente $(urgent M1)"; failed=1; fi
kill $events
# Um grupo em abas que não é a pilha fica como está
swaymsg -q workspace 10
kill "$first"; wait "$first" 2>/dev/null
open_window G1
open_window G2
open_window G3
on G2 "splitv"
on G2 "focus"
open_window G4
on G4 "layout tabbed"
swaydesk-main-stack 2>>/tmp/main-stack.log &
first=$!
sleep 1.5
open_window G5
sleep 1.5
now=$(swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n):
    if n["type"] == "con" and n["layout"] == "tabbed":
        print(" ".join(sorted(c["name"] for c in n["nodes"] if c["name"] in ("G2", "G4", "G5"))))
    for c in n["nodes"]:
        walk(c)
walk(json.load(sys.stdin))' | grep -c "G2 G4")
if [ "$now" = 1 ]; then echo "ok      as abas do usuário ficam"; else echo "FALHOU  as abas se desfizeram"; failed=1; fi
# Janelas abertas com a tela desligada são arrumadas quando ela liga
swaymsg -q "output * power off"
swaymsg -q workspace 8
open_window P
open_window Q
open_window R
sleep 1
swaymsg -q "output * power on"
sleep 1.5
now=$(swaymsg -t get_tree | python3 -c '
import json, sys
def s(n):
    return n["name"] if not n["nodes"] else n["layout"] + "(" + " ".join(map(s, n["nodes"])) + ")"
def walk(n):
    if n["type"] == "workspace" and n["name"] == "8":
        print(s(n))
    for c in n["nodes"]:
        walk(c)
walk(json.load(sys.stdin))')
if [ "$now" = "splith(P splitv(Q R))" ]; then echo "ok      a tela religada é arrumada"; else echo "FALHOU  tela religada: $now"; failed=1; fi
# Com a pilha em abas, as teclas comuns não param a arrumação nem desfazem as abas
swaymsg -q workspace 11
open_window T1
open_window T2
open_window T3
open_window T4
sleep 1
on T2 "focus"
swaymsg -q layout tabbed
sleep 1.5
tabbed() {
  swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n):
    if n["type"] == "workspace" and n["name"] == "11":
        a = n["nodes"]
        if len(a) == 1 and n["layout"] == "splitv":
            a = a[0]["nodes"]
        ok = len(a) == 2 and not a[0]["nodes"] and a[1]["layout"] == "tabbed" and len(a[1]["nodes"]) == 3
        print("ok" if ok and not any(c["nodes"] for c in a[1]["nodes"]) else "ruim")
    for c in n["nodes"]:
        walk(c)
walk(json.load(sys.stdin))'
}
for command in "move up" "move down" "splitv"; do
  on T2 "focus"; swaymsg -q "$command"
  # `splitv` não emite evento: uma janela nova, logo fechada, provoca a leitura
  [ "$command" != splitv ] || { open_window T5; sleep 1.5; on T5 kill; }
  sleep 1.5
  if [ "$(tabbed)" = ok ]; then echo "ok      pilha em abas: $command não para a arrumação"; else echo "FALHOU  pilha em abas: $command"; failed=1; fi
done
# A pilha em `stacking`, ao vivo, e um grupo alheio dentro dela
swaymsg -q workspace 12
for n in S1 S2 S3; do open_window "$n"; done
WS=12 expect "três janelas" "splith(S3 splitv(S2 S1))"
on S1 "focus"
swaymsg -q layout stacking
sleep 1
open_window S4
WS=12 expect "a pilha em stacking fica" "splith(S4 stacked(S3 S2 S1))"
on S3 "move right"
WS=12 expect "e a ordem dela também" "splith(S4 stacked(S3 S2 S1))"
open_window S5
WS=12 expect "mais uma" "splith(S5 stacked(S4 S3 S2 S1))"
# Num lote só: um split de uma janela na pilha se desfaz na releitura
swaymsg -q '[title="^S1$"] splitv; [title="^S1$"] layout tabbed; [title="^S1$"] mark g; [title="^S5$"] move container to mark g; [title="^S1$"] unmark g'
sleep 1
now=$(WS=12 shape)
open_window S6
sleep 1.5
if swaymsg -t get_tree | python3 -c '
import json, sys
def walk(n):
    names = {c["name"] for c in n["nodes"]}
    return n["layout"] == "tabbed" and {"S1", "S5"} <= names or any(walk(c) for c in n["nodes"])
sys.exit(not walk(json.load(sys.stdin)))'; then echo "ok      o grupo alheio dentro da pilha fica"; else echo "FALHOU  grupo dentro da pilha: antes $now, agora $(WS=12 shape)"; failed=1; fi
swaymsg -q '[title="^S[0-9]$"] kill'
sleep 0.5
# Dividida a principal, mover uma aba da pilha para baixo não desfaz a divisão
swaymsg -q workspace 13
for n in D1 D2 D3 D4; do open_window "$n"; done
WS=13 expect "quatro janelas" "splith(D4 splitv(D3 D2 D1))"
on D1 "focus"
swaymsg -q layout tabbed
sleep 1
on D4 "splitv"
on D4 "focus"
open_window D5
WS=13 expect "a principal dividida" "splith(splitv(D4 D5) tabbed(D3 D2 D1))"
on D2 "focus"
swaymsg -q "move down"
sleep 1.5
case $(WS=13 shape) in
  *"splitv(D4 D5)"*) echo "ok      a divisão da principal fica depois do move down numa aba";;
  *) echo "FALHOU  a divisão da principal se desfez: $(WS=13 shape)"; failed=1;;
esac
swaymsg -q '[title="^D[0-9]$"] kill'
sleep 0.5
# A janela da pilha passa para a esquerda da divisão: ela já não é a principal, e a área volta a ser arrumada
swaymsg -q workspace 16
for n in K1 K2; do open_window "$n"; sleep 0.5; done
WS=16 expect "duas janelas" "splith(K2 splitv(K1))"
on K2 "splitv"
on K2 "focus"
open_window K3
WS=16 expect "a principal dividida" "splith(splitv(K2 K3) splitv(K1))"
on K2 "focus; focus parent; mark --add g; [title=\"^K1$\"] swap container with mark g; [con_mark=\"^g$\"] unmark g"
WS=16 expect "a divisão fora do lugar da principal não para a arrumação" "splith(K3 splitv(K2 K1))"
# As abas que o usuário põe na área toda logo depois de um lote, antes de o componente reler a árvore, são dele
open_window K4
n=100; while ((n-- > 0)); do [ "$(WS=16 shape)" = "splith(K4 splitv(K3 K2 K1))" ] && break; done
on K4 "layout tabbed"
WS=16 expect "abas em volta de tudo logo depois de um lote ficam" "splith(tabbed(K4 splitv(K3 K2 K1)))"
swaymsg -q '[title="^K[0-9]$"] kill'
sleep 0.5
swaymsg -q '[title="^D[0-9]$"] kill'
sleep 0.5
# Janelas presas no workspace de passagem, com um nome de área que não se escreve num comando
swaymsg -q workspace 14
open_window E1
open_window E2
WS=14 expect "duas janelas" "splith(E2 splitv(E1))"
python3 - <<'PY'
# `rename workspace` com os dois tipos de aspas: o Sway só as tira das pontas
import os, socket, struct
s = socket.socket(socket.AF_UNIX)
s.connect(os.environ["SWAYSOCK"])
command = "rename workspace 14 to a'b\\\"c".encode()
s.sendall(b"i3-ipc" + struct.pack("=II", len(command), 0) + command)
print("       ", s.recv(4096)[14:].decode())
PY
name=$(swaymsg -r -t get_workspaces | python3 -c 'import json, sys; print(next(w["name"] for w in json.load(sys.stdin) if w["focused"]))')
case $name in *"'"*'"'*) echo "ok      a área em uso se chama $name";; *) echo "FALHOU  o nome com aspas não pegou: $name"; failed=1;; esac
# As duas presas deixam a área vazia: sem janela que sirva de marca, voltam por ser a área em uso, e não vão a outro monitor
for stuck in E1 "E1 E2"; do
  swaymsg -q "$(windows $stuck | while read -r id _; do printf '[con_id=%s] move container to workspace __main_stack;' "$id"; done)"
  sleep 1.5
  inside=$(swaymsg -t get_tree | WS=$name python3 -c '
import json, os, sys
def names(n): return [n["name"]] if not n["nodes"] else [x for c in n["nodes"] for x in names(c)]
def walk(n):
    if n["type"] == "workspace" and n["name"] == os.environ["WS"]: print(" ".join(sorted(names(n))))
    for c in n["nodes"]: walk(c)
walk(json.load(sys.stdin))')
  if [ "$inside" = "E1 E2" ]; then echo "ok      presas ($stuck): voltam à área de nome impossível"; else echo "FALHOU  presas ($stuck): na área há \"$inside\""; failed=1; fi
done
swaymsg -q '[title="^E[0-9]$"] kill'
sleep 0.5
# O ponteiro não vai ao meio da janela quando a área é refeita, com `mouse_warping container`: um clique diz onde ele está
swaymsg -q "workspace 15, mouse_warping container"
open_window W1
open_window W2
WS=15 expect "duas janelas" "splith(W2 splitv(W1))"
swaymsg -q "seat seat0 cursor set 1200 600"
open_window W3
WS=15 expect "a nova é a principal" "splith(W3 splitv(W2 W1))"
focused "com o foco" "15 W3"
swaymsg -q "seat seat0 cursor press button1, seat seat0 cursor release button1"
focused "o ponteiro ficou onde estava, sobre a pilha" "15 W1"
swaymsg -q "mouse_warping output"
# A principal fecha, e o foco vai à última da pilha: a que ficou no lugar tem a mesma largura
swaymsg -q "workspace 17"
for name in L1 L2 L3 L4; do open_window $name; done
WS=17 expect "quatro janelas" "splith(L4 splitv(L3 L2 L1))"
on L4 "resize set width 900 px"
sleep 0.7
on L1 focus
on L4 focus
on L4 kill
WS=17 expect "a primeira da pilha é a principal" "splith(L3 splitv(L2 L1))"
focused "a usada antes dela tem o foco" "17 L1"
sleep 0.7
if [ "$(WS=17 shape width)" = 900 ]; then echo "ok      com a mesma largura"; else echo "FALHOU  largura: $(WS=17 shape width)"; failed=1; fi
# Sem processo nenhum por leitura: só o próprio componente
if [ "$(pgrep -u "$(id -u)" -c -f 'swaymsg')" = 0 ]; then echo "ok      nenhum swaymsg no ar"; else echo "FALHOU  há swaymsg no ar"; failed=1; fi
component=$first
swaymsg -q exit
ended "o Sway sai: sai sem erro" 0
[ $failed = 0 ] || cat /tmp/main-stack.log
exit $failed
