#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: com o UID 64000, e não o seu,
# o pgrep -u da sua sessão não os acha.
# A tampa do notebook com o resto da sessão no ar: as áreas por monitor, o "principal e pilha", o indicador do layout, os avisos, o menu da
# sessão e o bloqueio. A tela interna apaga e volta com cada um deles à vista: nada some, nada fica preso sem ser visto, e com a tela
# bloqueada nada aparece por trás. Roda como o headless-displays-lid.sh (swaydesk-displays), com o mesmo docker run e mais, em /bin:
# swaydesk-workspaces swaydesk-main-stack swaydesk-osd-bar swaydesk-notifd swaydesk-session-menu swaydesk-lock.
# O bloqueio pede o gtk4-layer-shell 1.2 (swaydesk-smoke:arch); no Debian 13 essa parte sai como SKIP. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-lid.sh
mkdir -p "$HOME/.local/bin" /tmp/fake
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do cp "$f" "$HOME/.local/bin/"; done
rm -f "$HOME/.local/bin/session-action"
printf '#!/bin/sh\necho "$1" >> /tmp/actions\n' > "$HOME/.local/bin/session-action"
printf '#!/bin/sh\n:\n' > /tmp/fake/bar
chmod +x "$HOME/.local/bin/session-action" /tmp/fake/bar
export SWAYDESK_WORKSPACES_BAR=/tmp/fake/bar
bin=$HOME/.local/bin

# Tudo o que não é o fundo é uma superfície ou uma janela à vista: o fundo é um magenta que nada usa. Numa imagem sem o swaybg ele não se
# aplica, e vale a cor do próprio Sway: a que a tela vazia tiver no começo ($ground)
back() { swaymsg -q "output * bg ${1:-#ff00ff} solid_color"; }
# Uma saída recém-religada e não repintada prende o grim: um fundo de novo força o quadro
grab() {  # grab SAÍDA ARQUIVO
  local _
  for _ in 1 2 3 4 5 6 7 8; do back '#ff00fe'; back; timeout 1 grim -o "$1" -t ppm "$2" && return; done
  return 1
}
# Quantos pontos de $1 têm a cor $2 (RRGGBB), ou, com $2 um arquivo, quantos são diferentes nos dois. Olha um em cada 7: o indicador do
# layout fica 1 s na tela, e contar todos levaria quase isso
points() {
  python3 - "$@" <<'PY'
import sys
def pixels(path):
    data = open(path, "rb").read().split(maxsplit=4)
    return data[1:3], data[4]
size, one = pixels(sys.argv[1])
total = len(one) // 3
if not sys.argv[2].startswith("/"):
    color = bytes.fromhex(sys.argv[2])
    print(7 * sum(1 for i in range(0, total * 3, 21) if max(abs(one[i + k] - color[k]) for k in range(3)) < 5))
else:
    other_size, two = pixels(sys.argv[2])
    print(total if size != other_size else 7 * sum(1 for i in range(0, total * 3, 21) if max(abs(one[i + k] - two[i + k]) for k in range(3)) > 25))
PY
}
# Há alguma coisa além do fundo na tela? Só vale numa área vazia. Sem captura nenhuma, nem covered nem bare dizem que sim
other_points() { rm -f /tmp/screen.ppm; grab "$1" /tmp/screen.ppm && echo $(( $(size_of /tmp/screen.ppm) - $(points /tmp/screen.ppm $ground) )); }
covered() { local n; n=$(other_points "$1") && (( n > 400 )); }
size_of() { python3 -c 'import sys; w, h = open(sys.argv[1], "rb").read(40).split()[1:3]; print(int(w) * int(h))' "$1"; }
bare() { local n; n=$(other_points "$1") && (( n <= 400 )); }
alive() { kill -0 "$1" 2>/dev/null && echo yes || echo no; }

cat > /tmp/win.py <<'PY'
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
GLib.set_prgname(sys.argv[1])
w = Gtk.Window(title=sys.argv[1]); w.connect("destroy", Gtk.main_quit)
if len(sys.argv) > 2:  # de uma cor só, em tela cheia
    css = Gtk.CssProvider(); css.load_from_data(b"window { background: %s; }" % sys.argv[2].encode())
    w.get_style_context().add_provider(css, 900); w.fullscreen()
w.show_all(); Gtk.main()
PY
# "a:HEADLESS-1 b:HEADLESS-2", cada janela com a tela dela; uma no scratchpad ou na área de passagem do main-stack sai como "perdida"
places() {
  swaymsg -r -t get_tree | python3 -c 'import json, sys
found = []
def walk(node, output, area):
    if node["type"] == "output": output = node["name"]
    if node["type"] == "workspace": area = node["name"]
    if node.get("app_id") in list("abcdef"):
        found.append("%s:%s" % (node["app_id"], "perdida" if output == "__i3" or area.startswith("__") else output))
    for child in node["nodes"] + node["floating_nodes"]: walk(child, output, area)
walk(json.load(sys.stdin), None, "")
print(" ".join(sorted(found)))'
}
are_at() { [ "$(places)" = "$1" ]; }
wait_places() { wait_for are_at "$1"; places; }
opened() { places | tr ' ' '\n' | grep -q "^$1:"; }
win() { python3 /tmp/win.py "$@" 2>/dev/null & wait_for opened "$1"; }
# A forma da área em que está a janela a, a largura da principal e a janela com o foco: "splith(c splitv(b a)) 640 foco b"
shape() {
  swaymsg -r -t get_tree | python3 -c 'import json, sys
def names(node): return [node["app_id"]] if node.get("app_id") else [x for c in node["nodes"] for x in names(c)]
def show(node): return node["app_id"] if node.get("app_id") else node["layout"] + "(" + " ".join(map(show, node["nodes"])) + ")"
def focused(node):
    if node["focused"]: return node.get("app_id") or node["type"]
    return next(filter(None, map(focused, node["nodes"] + node["floating_nodes"])), None)
def walk(node):
    if node["type"] == "workspace" and "a" in names(node):
        # A arrumação pode ficar num contêiner que ocupa a área toda: na tela é o mesmo
        while len(node["nodes"]) == 1 and node["nodes"][0]["nodes"]: node = node["nodes"][0]
        return show(node), node["nodes"][0]["rect"]["width"]
    return next(filter(None, map(walk, node["nodes"])), None)
tree = json.load(sys.stdin)
print(*(walk(tree) or ["nada"]), "foco", focused(tree))'
}
is_shape() { [ "$(shape)" = "$1" ]; }
wait_shape() { wait_for is_shape "$1"; sleep 1; shape; }

start_workspaces() { "$bin/swaydesk-workspaces" daemon 2>> /out/workspaces.log & areas=$!; sleep 2; }
lid open; start_daemon; back; sleep 1; grab HEADLESS-1 /tmp/ground.ppm
ground=$(python3 -c 'print(open("/tmp/ground.ppm", "rb").read()[-3:].hex())')
start_workspaces
"$bin/swaydesk-main-stack" 2> /out/main-stack.log & stack=$!
sleep 1; reset
# go TELA ÁREA: a área N da tela, à vista e com o foco. O serviço desfaz um foco seguido, em até 40 ms, de uma mudança numa tela (é o
# Sway que o muda quando uma sai), e o fundo que o grab troca é uma: daí a espera
on_output() {
  swaymsg -r -t get_workspaces | python3 -c 'import json, sys
sys.exit([sys.argv[1:]] != [[w["output"], w["name"].split(":")[-1]] for w in json.load(sys.stdin) if w["focused"]])' "$1" "$2"
}
go() { swaymsg -q focus output "$1"; "$bin/swaydesk-workspaces" go "$2"; wait_for on_output "$1" "$2"; sleep 0.5; }

# O arranjo: três janelas na interna, em principal e pilha, o foco na pilha
go HEADLESS-1 3; win a; win b; win c; sleep 1
swaymsg -q '[app_id=b] focus'; sleep 0.5
home="a:HEADLESS-1 b:HEADLESS-1 c:HEADLESS-1" away="a:HEADLESS-2 b:HEADLESS-2 c:HEADLESS-2" before=$(shape)
echo "nota    o arranjo: $before"
lid closed
expect "fechada, a pilha inteira vai para o monitor" "$away" "$(wait_places "$away")"
expect "com o mesmo desenho e o mesmo foco" "${before%% [0-9]*} b" "$(sleep 2; shape | sed 's/ [0-9]* foco//')"
lid open
expect "aberta, ela volta" "$home" "$(wait_places "$home")"
expect "com o desenho, a largura e o foco de antes" "$before" "$(wait_shape "$before")"

# Uma janela abre no instante em que a tampa fecha, e uma fecha quando ela abre
lid closed & python3 /tmp/win.py d 2>/dev/null & wait_for opened d
expect "uma janela que abre ao fechar a tampa: nenhuma se perde" "$away d:HEADLESS-2" "$(wait_places "$away d:HEADLESS-2")"
expect "nem depois" "$away d:HEADLESS-2" "$(sleep 3; places)"
lid open & swaymsg -q '[app_id=d] kill'; wait $!
expect "uma que fecha ao abrir a tampa: as outras voltam" "$home" "$(wait_places "$home")"
expect "arrumadas" "yes" "$(sleep 2; shape | grep -q '^splith(. splitv(. .)) ' && echo yes || shape)"

# Fechar e abrir a tampa no meio da arrumação, várias vezes
for _ in 1 2 3; do lid closed; sleep 0.2; lid open; sleep 0.3; done
expect "a tampa três vezes seguidas: nenhuma se perde" "$home" "$(wait_places "$home")"

# As áreas por monitor reiniciadas com a tampa fechada: esquecem de que tela eram as janelas (limite conhecido), e nenhuma se perde
lid closed; wait_places "$away" > /dev/null
kill $areas; wait $areas 2>/dev/null; start_workspaces
expect "as áreas reiniciadas com a tampa fechada: as janelas ficam no monitor" "$away" "$(sleep 2; places)"
lid open; wait_layout "$both" > /dev/null; sleep 4
echo "nota    abertas depois disso: $(places)"
expect "e ao abrir nenhuma se perde" "3 0" "$(places | wc -w) $(places | grep -c perdida)"
expect "as áreas e a pilha seguem no ar" "yes yes" "$(alive $areas) $(alive $stack)"
swaymsg -q '[app_id=a] kill; [app_id=b] kill; [app_id=c] kill'; wait_for are_at ""

# O indicador do layout: só numa tela acesa, e some
env -u G_DEBUG "$bin/swaydesk-osd-bar" 2> /out/osd.log & card=$!
wait_for test -s "$XDG_RUNTIME_DIR/sway-osd-bar.pid"; sleep 0.5
go HEADLESS-2 5; go HEADLESS-1 5
expect "controle: as duas telas vazias" "yes" "$(wait_for bare HEADLESS-1 && wait_for bare HEADLESS-2 && echo yes)"
"$bin/sway-osd" layout; expect "controle: o indicador aparece na interna" "yes" "$(wait_for covered HEADLESS-1 && echo yes)"
"$bin/sway-osd" layout; sleep 0.3; lid closed; wait_layout "$outer" > /dev/null
expect "a tampa fecha com o indicador à vista: ele não fica" "yes" "$(sleep 3; wait_for bare HEADLESS-2 && echo yes)"
"$bin/sway-osd" layout
expect "com a tampa fechada, ele aparece no monitor" "yes" "$(wait_for covered HEADLESS-2 && echo yes)"
expect "e some" "yes" "$(wait_for bare HEADLESS-2 && echo yes)"
lid open; wait_layout "$both" > /dev/null; sleep 1
expect "aberta, não ficou nada na interna" "yes" "$(wait_for bare HEADLESS-1 && echo yes)"
swaymsg -q focus output HEADLESS-1; "$bin/sway-osd" layout
expect "e ele aparece nela outra vez" "yes" "$(wait_for covered HEADLESS-1 && echo yes)"
wait_for bare HEADLESS-1
expect "o indicador segue no ar" "yes" "$(alive $card)"
kill $card; wait $card 2>/dev/null

# Um aviso crítico, que fica na tela: vai para o monitor e continua à vista
"$bin/swaydesk-notifd" 2> /out/notifd.log & notices=$!
notify() { python3 /repo/rust/scripts/notify.py "$@"; }
wait_for eval 'notify list > /dev/null 2>&1'
swaymsg -q focus output HEADLESS-1
id=$(notify notify "Bateria fraca" "Restam 10%." --app Energia --critical)
on_screen() { local o; for o in $(layout | tr ' ' '\n' | cut -d: -f1); do covered "$o" && return; done; return 1; }
expect "controle: o aviso está à vista" "yes" "$(wait_for on_screen && echo yes)"
lid closed; wait_layout "$outer" > /dev/null
expect "a tampa fecha: o aviso está no monitor" "yes $id" "$(sleep 2; wait_for covered HEADLESS-2 && echo yes) $(notify list)"
lid open; wait_layout "$both" > /dev/null
expect "ela abre: ele continua à vista" "yes $id" "$(sleep 2; wait_for on_screen && echo yes) $(notify list)"
notify clear
expect "e sai das duas telas" "yes" "$(wait_for bare HEADLESS-1 && wait_for bare HEADLESS-2 && echo yes)"
expect "os avisos seguem no ar" "yes" "$(alive $notices)"

# O menu da sessão na interna: a tampa fecha-o ou leva-o para o monitor, e uma tecla nunca age sem ele à vista
open_menu() { : > /tmp/actions; swaymsg -q focus output HEADLESS-1; "$bin/swaydesk-session-menu" >> /out/menu.log 2>&1 & menu=$!; wait_for covered HEADLESS-1; }
open_menu; wtype l
expect "controle: a tecla l no menu à vista bloqueia" "lock" "$(wait_for test -s /tmp/actions; cat /tmp/actions)"
kill $menu 2>/dev/null; wait $menu 2>/dev/null; wait_for bare HEADLESS-1
unseen_key() {  # unseen_key TELA: a tecla l, com o menu que foi para lá ou fechou. "yes" se agiu sem ele à vista
  local seen=no
  covered "$1" && seen=yes
  : > /tmp/actions; wtype l; sleep 1
  [ -s /tmp/actions ] && [ $seen = no ] && echo yes || echo no
}
open_menu; lid closed; wait_layout "$outer" > /dev/null; sleep 1
echo "nota    a tampa fechou com o menu aberto: no ar, $(alive $menu); à vista no monitor, $(covered HEADLESS-2 && echo yes || echo no)"
expect "a tampa fecha com o menu aberto: nenhuma tecla age às escondidas" "no" "$(unseen_key HEADLESS-2)"
kill $menu 2>/dev/null; wait $menu 2>/dev/null; wait_for bare HEADLESS-2
win f; wtype -M ctrl -m ctrl
expect "e o teclado volta para as janelas" "foco f" "$(shape | grep -o 'foco.*')"
swaymsg -q '[app_id=f] kill'; wait_for are_at ""
"$bin/swaydesk-session-menu" >> /out/menu.log 2>&1 & menu=$!; wait_for covered HEADLESS-2
lid open; wait_layout "$both" > /dev/null; sleep 1
expect "a tampa abre com o menu no monitor: ele continua à vista, ou fechou" "yes" "$( { [ "$(alive $menu)" = no ] || on_screen; } && echo yes)"
kill $menu 2>/dev/null; wait $menu 2>/dev/null

expect "nenhum pânico nos componentes" "0" "$(cat /out/{workspaces,main-stack,osd,notifd,menu,daemon}.log | grep -c panicked)"

# A tela bloqueada, por último: o locker de teste não aceita senha nenhuma
if ! "$bin/swaydesk-lock" --check 2> /out/lock-check.log; then
  # Só a biblioteca velha (o Debian 13) o dispensa: sem o binário, ou com outro erro, os casos dele faltariam em silêncio
  grep -q 'has no session lock' /out/lock-check.log || { echo "FALHOU  o bloqueio não roda aqui: $(tail -n 1 /out/lock-check.log)"; exit 1; }
  echo "SKIP    o bloqueio: $(tail -n 1 /out/lock-check.log)"
  exit $failed
fi
reset
lit() { layout | tr ' ' '\n' | cut -d: -f1; }
# Uma janela aparece em algum momento de $1 segundos, numa tela acesa? As duas são magenta, em tela cheia
# Cada tela acesa no fim tem de ter sido vista: "no" nunca quer dizer que nenhuma captura deu certo
peeks() {
  local end=$(( $(date +%s) + $1 )) o seen=" "
  while (( $(date +%s) < end )); do
    for o in $(lit); do
      rm -f /tmp/peek.ppm
      timeout 1 grim -o "$o" -t ppm /tmp/peek.ppm 2>/dev/null || continue
      (( $(points /tmp/peek.ppm ff00ff) > 0 )) && { echo "yes ($o)"; return; }
      seen="$seen$o "
    done
  done
  for o in $(lit); do [[ $seen == *" $o "* ]] || { echo "sem captura de $o"; return; }; done
  echo no
}
# O que se digita aparece no campo desta tela, e sai com o BackSpace. Até 3 vezes: o relógio pode mudar no meio
types_on() {
  local _ typed erased
  for _ in 1 2 3; do
    rm -f /tmp/empty.ppm /tmp/typed.ppm /tmp/erased.ppm
    grab "$1" /tmp/empty.ppm || continue
    wtype aaaaaaaaaaaa; sleep 0.7; grab "$1" /tmp/typed.ppm
    for _ in {1..12}; do wtype -k BackSpace; done; sleep 0.7
    grab "$1" /tmp/erased.ppm && [ -s /tmp/typed.ppm ] || continue
    typed=$(points /tmp/empty.ppm /tmp/typed.ppm) erased=$(points /tmp/empty.ppm /tmp/erased.ppm)
    (( typed > 200 && erased < 200 )) && { echo yes; return; }
  done
  echo "no (${typed:-sem captura} ${erased:-})"
}
swaymsg -q focus output HEADLESS-1; win e '#ff00ff'; swaymsg -q focus output HEADLESS-2; win f '#ff00ff'; sleep 1
expect "controle: sem o bloqueio, as janelas aparecem" "yes" "$(peeks 2 | cut -d' ' -f1)"
swaymsg -q focus output HEADLESS-1
SWAY_LOCK_IMPL=rust "$bin/sway-lock"; expect "bloqueou" "0" "$?"
locker() { pgrep -u "$(id -u)" -x swaydesk-lock; }
first=$(locker)
sleep 3
expect "controle: nada por trás do bloqueio" "no" "$(peeks 2)"
expect "controle: o que se digita aparece" "yes" "$(types_on HEADLESS-1)"
lid closed
expect "bloqueada, a tampa fecha: nada aparece por trás" "no" "$(peeks 4)"
expect "a interna apagou" "$outer" "$(layout)"
expect "e o que se digita aparece no monitor" "yes" "$(types_on HEADLESS-2)"
lid open
expect "a tampa abre: nada aparece por trás" "no" "$(peeks 4)"
expect "as duas acesas" "$both" "$(layout)"
expect "e o que se digita aparece" "yes" "$(types_on HEADLESS-1)"
lid closed; wait_layout "$outer" > /dev/null; sleep 1
swaymsg -q output HEADLESS-2 unplug
expect "o cabo sai com a tampa fechada: nada aparece por trás" "no" "$(peeks 4)"
expect "a interna acendeu" "HEADLESS-1" "$(layout | cut -d: -f1)"
expect "e o que se digita aparece nela" "yes" "$(types_on HEADLESS-1)"
expect "é o mesmo bloqueio desde o começo" "$first" "$(locker)"
expect "nenhum pânico no bloqueio" "0" "$(grep -c panicked "$XDG_RUNTIME_DIR/sway-lock.log")"
exit $failed
