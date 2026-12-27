#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: um
# Sway ou uma janela esquecida confunde a sua sessão.
# Com as áreas por monitor (swaydesk-workspaces), onde fica o teclado quando um monitor cai e volta: a saída, a área e a janela.
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces-focus.sh
#
# A regra: volta para onde a pessoa estava, a não ser que ela tenha ido para outra janela ou área enquanto a tela estava fora. O que o
# Sway ou o serviço faz sozinho não conta como escolha dela.
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh

# O swaymsg do serviço, que se pode deixar lento (/tmp/slow) ou sem uma resposta (/tmp/fail tem o pedido). Com o /tmp/ident ("SAÍDA
# MODELO" por linha), as saídas são monitores de marca conhecida e sem número de série. O /tmp/stuck prende um atalho por 2 s
cat >/tmp/ws-bin/swaymsg <<'S'
#!/bin/bash
if [ -n "${FROM_WS:-}" ]; then
  if [ -e /tmp/fail ] && [[ "$*" == *"$(cat /tmp/fail)"* ]]; then rm /tmp/fail; exit 1; fi
  if [ -e /tmp/ident ] && [[ "$*" == *get_outputs* ]]; then
    /usr/bin/swaymsg "$@" | python3 -c '
import json, sys
models = dict(line.split() for line in open("/tmp/ident"))
print(json.dumps([dict(o, make="Acme", model=models.get(o["name"], "C"), serial="Unknown") for o in json.load(sys.stdin)]))'
    exit
  fi
  if [ -e /tmp/slow ] && [[ "$*" != *subscribe* && "$*" != *"-t get"* ]]; then sleep 0.3; fi
elif [ -e /tmp/stuck ] && [[ "$*" == *"$(cat /tmp/stuck)"* ]]; then rm /tmp/stuck; sleep 2; fi
exec /usr/bin/swaymsg "$@"
S
chmod +x /tmp/ws-bin/swaymsg
one=HEADLESS-1 two=HEADLESS-2
off() { m output "$1" disable; }
on() { m output "$1" enable; }
go() { m focus output "$1"; $ws go "$2"; }
# A área, a saída e a janela com o teclado: "13:3@2 b1"
at() {
  echo "$(onto) $(swaymsg -r -t get_tree | python3 -c '
import json, sys
def leaf(n):
    inside = {c["id"]: c for c in n["nodes"] + n["floating_nodes"]}
    first = next(iter(n.get("focus") or []), None)
    return leaf(inside[first]) if first in inside else n.get("app_id") or "-"
print(leaf(json.load(sys.stdin)))')"
}
clean() { for i in 1 2; do for app in a1 a2 b1 b2 b3 c1 x1; do m "[app_id=$app] kill"; done; sleep 0.5; done; }
closed() { ! has "$1"; }
names() { swaymsg -r -t get_workspaces | python3 -c 'import json, sys; print(*[w["name"] for w in json.load(sys.stdin)])'; }

start() { FROM_WS=1 $ws daemon 2>>/tmp/ws.log & sleep "${1:-3}"; }
# O serviço cai sem poder arrumar nada
crash() { pkill -9 -u "$(id -u)" -f "$ws daemon"; sleep 0.3; }
# E a sessão recomeça do zero: sem o arquivo nem o primeiro monitor lembrado, e sem as áreas que ele fixou no Sway
fresh() { crash; rm -f "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json "$HOME"/.local/state/*/workspaces-first-monitor; m reload; m output $three disable; sleep 1; }
start

# --- Volta curta, com janelas em duas áreas. A 11:1 é a do login, que nasceu com outro nome: o Sway 1.10 não a devolve, e o serviço
# a traz. Por isso é o primeiro caso
go $two 1; win b1; go $two 3; win b2; go $one 4; win a1; m focus output $two; sleep 1
off $two; sleep 1; on $two; sleep 1; want "a short drop: at once in the area in use, not in the one brought back" "13:3@2 b2" "$(at)"; settle
want "and at the end" "13:3@2 b2" "$(at)"; clean

# --- Uma ausência longa, sem ninguém mexer
go $one 3; win a1; go $two 3; win b1; m layout tabbed; win b2; win b3; m '[app_id=b1] focus'; sleep 1
off $two; settle; on $two; settle
want "the output in use is away for long: the same tab has the keyboard" "13:3@2 b1" "$(at)"; clean
go $two 3; win b1; go $one 3; win a1; sleep 1; off $one; settle; on $one; settle
want "the first output too" "3@1 a1" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; settle; on $two; settle
want "and an empty area" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 4; win b1; sleep 1; off $two; settle; $ws go 5; settle; on $two; settle
want "unless the user went to another area meanwhile" "5@1 -" "$(at)"; clean
go $one 3; win a1; go $two 3; win b1; sleep 1; m output $one disable, output $two disable; sleep 2; on $one; settle; on $two; settle
want "both off, and the one in use returns late" "13:3@2 b1" "$(at)"; clean

# --- A pessoa escolheu
go $one 3; win a1; go $two 4; win b1; $ws go 5; win b2; $ws go 4; sleep 1; off $two; sleep 0.5; on $two; sleep 1; $ws go 5; sleep 0.3; off $two; sleep 0.5; on $two; settle
want "an area chosen between two drops" "15:5@2 b2" "$(at)"; clean
for first in $one $two; do
  go $one 4; go $two 2; sleep 1; off $two; sleep 0.5; $ws go 5; sleep 0.5; off $one; sleep 0.5
  on $first; sleep 0.5; [ $first = $one ] && on $two || on $one; settle
  want "a choice made before both went off, ${first: -1} back first" "5@1 -" "$(at)"; clean
done
go $one 3; win a1; go $two 2; m focus output $one; settle; m focus output $two; off $two; sleep 1; on $two; settle
want "an output chosen right before it drops" "12:2@2 -" "$(at)"; clean

# --- O que não é escolha
go $one 3; win a1; go $two 2; sleep 1; off $two; sleep 0.5; m '[app_id=a1] kill'; sleep 0.5; on $two; settle
want "the window that got the keyboard closes by itself" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; daemon=$(pgrep -u "$(id -u)" -f "$ws daemon"); kill -STOP $daemon; off $two; sleep 0.5; on $two; sleep 0.3; kill -CONT $daemon; settle
want "a drop that is over before the service sees it" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; echo get_tree >/tmp/fail; off $two; sleep 1; on $two; settle; rm -f /tmp/fail
want "Sway did not answer once" "12:2@2 -" "$(at)"; clean

# --- O que o foco não pode estragar
go $one 3; win a1; win x1; m '[app_id=x1] fullscreen enable'; go $two 3; win b1; sleep 1; before=$(tree); off $one; settle; on $one; settle
want "a full screen window that came and went keeps its full screen" "$before" "$(tree)"
want "and the keyboard is where it was" "13:3@2 b1" "$(at)"; clean
go $one 3; win a1; go $two 2; win b1; m move workspace to output $one; sleep 1; off $two; sleep 1; on $two; settle
want "an area taken to the other output keeps its name and the keyboard" "12:2@1 b1" "$(at)"; clean
go $one 3; win a1; go $two 3; win b1; sleep 1; off $two; settle; m '[app_id=a1] focus'; sleep 1; m '[app_id=b1] focus'; m '[app_id=a1] focus'; on $two; settle
want "a window chosen while the output was away, in the same area" "3@1 a1" "$(at)"; clean

# --- Sem nenhuma tela sair, o teclado é da pessoa
go $one 3; win a1; win a2; m '[app_id=a1] focus'; sleep 1; m reload; sleep 1; m '[app_id=a2] focus'; settle
want "another window right after a reload" "3@1 a2" "$(at)"
m reload; sleep 1; m '[app_id=a1] focus'; m reload; settle
want "and between two reloads" "3@1 a1" "$(at)"; clean
go $one 4; win a1; go $two 4; win b2; go $two 3; win b1; m 'rename workspace to "13: web"'; sleep 0.5; m focus output $one; sleep 1; off $two; sleep 1; on $two; settle
want "a renamed workspace is still the one in view after a short drop" "13: web 4*" "$(seen)"; clean
go $one 3; win a1; m 'rename workspace to "3: web"'; sleep 1; m reload; settle
want "a workspace the user renamed" "3: web@1 a1" "$(at)"; clean
go $one 3; win a1; sleep 1; m 'workspace number 5; reload'; settle
want "a workspace chosen right before a reload" "5@1 -" "$(at)"; clean
go $one 3; win a1; go $two 3; win b1; sleep 1
printf '[enabled]\nworkspaces_per_monitor = false\n' >"$conf"; m reload; settle; : >"$conf"; m reload; settle
want "the feature off and on again" "@2 b1" "$(at | sed 's/^[^@]*//')"; clean
printf '[enabled]\nworkspaces_per_monitor = false\n' >"$conf"; m reload; settle; m focus output $one; m workspace number 3; win a1
m 'rename workspace to "3: web"'; : >"$conf"; m reload; settle
want "a workspace used and renamed with the feature off" "3: web@1 a1" "$(at)"; clean; m 'rename workspace "3: web" to "3"'

# --- Alguém usando a outra tela enquanto a em uso está fora. O cursor que anda por comando conta como uso, como uma tecla
use() { for _ in $(seq $(($1 * 2))); do m seat - cursor move 1 1; sleep 0.5; done; }
go $one 3; win a1; go $two 2; sleep 1; off $two; sleep 4; use 7 & sleep 3; on $two; wait $!; settle
want "someone is using the other output, in the same window: the keyboard stays" "3@1 a1" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; sleep 4; use 1; sleep 4; on $two; settle
want "unless they stopped" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; sleep 0.5; m seat - cursor move 1 1; sleep 0.5; on $two; settle
want "a short drop, with the mouse moving" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; sleep 4; on $two; sleep 1; use 1; settle
want "the mouse right after the output is back" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; settle; off $one; sleep 2; m output $one enable, output $two enable; use 4; settle
want "both back together, with someone typing right after" "12:2@2 -" "$(at)"; clean
# Sem pausa nenhuma, só a versão 2 do aviso (Sway 1.11) garante que é uso: num vídeo, a 1 se cala do mesmo jeito
go $one 3; win a1; go $two 2; sleep 1; use 12 & sleep 1; off $two; sleep 6; on $two; wait $!; settle
# O SwayFX se numera à parte (0.6): o que vale é o Sway em que se baseia
if swaymsg -r -t get_version | python3 -c 'import json, sys
v = json.load(sys.stdin)
base = v.get("sway_original_version") or "%d.%d" % (v["major"], v["minor"])
sys.exit(tuple(map(int, base.split(".")[:2])) < (1, 11))'; then stays="3@1 a1"; else stays="12:2@2 -"; fi
want "someone who never stops using it" "$stays" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; m seat - cursor move 1 1; off $two; sleep 4; win b1; sleep 3; on $two; settle
want "a window that opens by itself takes the keyboard for a while only" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; m seat - cursor move 1 1; off $two; sleep 4; on $two; sleep 0.5; win b1; settle
want "nor one that opens right after the output is back" "12:2@2 -" "$(at)"; clean
go $one 3; win a1; go $two 2; sleep 1; off $two; settle; m 'rename workspace "3" to "3: web"'; sleep 1; on $two; settle
want "a workspace that a program renames is not the user" "12:2@2 -" "$(at)"; clean
want "no one listens with both outputs on" "0" "$(ls -l /proc/$(pgrep -u "$(id -u)" -f "$ws daemon")/fd | grep -c socket)"

# --- Uma tecla no meio da mudança
go $one 3; win a1; go $two 2; off $two; settle; on $two; sleep 1; go $two 3; settle
want "Super+3 on an output that has just come back" "13:3@2 -" "$(at)"; clean
go $one 3; win a1; go $two 3; win b1; win b2; m focus output $one; sleep 1; off $two; settle; touch /tmp/slow; on $two
named() { names | grep -q "$1"; }; wait_for named 13:3; $ws go 5; sleep 8; rm /tmp/slow
want "Super+5 while the windows go back" "5@1 -" "$(at)"; clean
go $one 4; win a1; go $two 3; win b1; win b2; off $one; settle; old=$(cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json); touch /tmp/slow; on $one
written() { [ "$(cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json)" != "$old" ]; }; wait_for written; $ws go 3; sleep 10; rm /tmp/slow
want "Super+3 between the new names and the renames: the windows stay on their output" "13:3@2=splith(b1 b2)  4@1=a1" "$(tree)"; clean

# --- Três telas
m create_output; settle; three=HEADLESS-3
go $three 6; go $one 4; go $two 2; sleep 1; off $three; sleep 0.5; m focus output $one; sleep 0.5; off $two; sleep 0.5; on $two; settle; on $three; settle
want "three outputs: a choice made with another one off" "4@1 -" "$(at)"; clean

go $one 4; win a1; go $two 3; go $three 6; sleep 1; m output $three disable, output $two disable; settle; m output $two enable, output $three enable; settle
want "two outputs that leave together" "26:6@3 -" "$(at)"; clean

go $two 3; win b1; m move workspace to output $one; sleep 1; m output $three disable; settle; m output $three enable; settle
want "a third output that leaves and returns does not touch an area the user took elsewhere" "13:3@1 b1" "$(at)"; clean
m output $three disable; settle

# --- Uma área que a pessoa levou para a outra tela fica nela depois de uma ausência longa
go $one 4; win a1; go $two 3; win b1; m move workspace to output $one; sleep 1; off $two; settle; on $two; settle
want "an area taken to the output that stays, while its own is away" "3@1=b1  4@1=a1" "$(tree)"; clean
go $one 3; win a1; m move workspace to output $two; sleep 1; off $two; settle; on $two; settle
want "an area taken to the output that leaves goes back to it" "13:3@2=a1" "$(tree)"; clean

# As duas com uma área 3: separadas até o monitor de onde ela veio sair; aí se juntam, e o Super+3 as alcança
for left in $two $one; do
  stays=$([ $left = $two ] && echo $one || echo $two)
  go $one 3; win a1; go $two 3; win b1; go $left 3; m move workspace to output $stays; sleep 1; before=$(tree)
  off $left; sleep 1; on $left; settle; want "both have an area 3, one taken from $left: a short drop" "$before" "$(tree)"
  go $left 3; want "and Super+3 on $left reaches it" "$([ $left = $two ] && echo "13:3@1 b1" || echo "3@2 a1")" "$(at)"
  go $stays 1; off $left; settle; go $stays 3; want "$left away: Super+3 on $stays reaches both" "a1 b1" "$(swaymsg -r -t get_tree | python3 -c '
import json, sys
def apps(n): return ([n["app_id"]] if n.get("app_id") else []) + [a for c in n["nodes"] + n["floating_nodes"] for a in apps(c)]
def seen(n): return n if n["type"] == "workspace" and n["name"] == sys.argv[1] else next((s for c in n["nodes"] for s in [seen(c)] if s), None)
print(*sorted(apps(seen(json.load(sys.stdin)))))' "$(onto | cut -d@ -f1)")"
  on $left; settle; go $stays 1; go $stays 3; want "$left back: too" "a1 b1" "$(state | tr ' ' '\n' | grep "^$(onto):" | cut -d: -f2- | sed 's/.*://' | tr ',' ' ')"; clean
done

go $two 3; win b1; m move workspace to output $one; sleep 0.5
want "the output left without areas gets one of its own" "11:1 13:3" "$(names | tr ' ' '\n' | sort | xargs)"; m '[app_id=b1] kill'; wait_for closed b1; go $one 1; go $two 3; win b2; sleep 0.5; off $two; settle; on $two; settle
want "an area opened again at home, after the one taken away was closed" "13:3@2=b2" "$(tree)"; clean
go $two 3; m move workspace to output $one; sleep 0.5; win b1; off $two; settle; on $two; settle
want "an area taken away empty, with a window opened there" "3@1=b1" "$(tree)"; clean

go $one 3; go $two 1; win b1; m move workspace to output $one; sleep 1; go $one 1; want "and Super+1 stays on the first output" "1@1 -" "$(at)"; clean

# --- Um atalho preso (o Sway demora) não segura os seguintes
keys=/repo/home/.local/bin/sway-ws; go $one 3; echo '"15:5"' >/tmp/stuck; m focus output $two; $keys 5 & sleep 0.05
began=$(date +%s%N); $keys 4; took=$((($(date +%s%N) - began) / 1000000)); echo "   the key after a stuck one: $took ms"
want "a stuck key holds the next one for a moment only" yes "$([ $took -lt 1400 ] && echo yes || echo "$took ms")"; wait $!; rm -f /tmp/stuck; settle
go $two 2; for _ in 1 2 3 4 5 6; do $keys next & done; wait $(jobs -p | tail -6); sleep 1
want "six quick steps are six steps" "18:8@2 -" "$(at)"
# E sem o sway-ws, como no trecho do Sway puro
go $two 2; for _ in 1 2 3 4 5 6; do $ws go next & done; wait $(jobs -p | tail -6); sleep 1
want "and without sway-ws" "18:8@2 -" "$(at)"

# --- O serviço cai e reabre: a ordem das telas é a da sessão, e não a do próximo login
crash; go $one 3; win a1; go $two 4; win b1; rm -f "$HOME"/.local/state/*/workspaces-first-monitor; before=$(tree); start
want "the service reopens: nothing changes" "$before" "$(tree)"; go $two 3; want "and Super+3 stays on the output" "13:3@2 -" "$(at)"; clean
go $two 3; win b1; m move workspace to output $one; crash; start; off $two; settle; on $two; settle
want "it reopens after an area was taken to the other output" "3@1=b1" "$(tree)"; clean
fresh; off $one; sleep 1; start; on $one; settle; go $one 3; win a1; go $two 4; win b1
want "the first output came later" "13:3@1=a1  4@2=b1" "$(tree)"
printf 'primary_monitor = "HEADLESS-1"\n' >"$conf"; go $one 3; want "Super+3 before it dies" "13:3@1 a1" "$(at)"; crash; start
want "another main monitor is for the next login" "13:3@1=a1  4@2=b1" "$(tree)"
go $one 3; want "Super+3 after it reopens" "13:3@1 a1" "$(at)"; go $one 5; want "and a new area" "15:5@1 -" "$(at)"
crash; off $one; start 6; want "a monitor that left while it was down" "3@2=a1  4@2=b1" "$(tree)"; on $one; settle; want "and its window goes back" "13:3@1=a1  4@2=b1" "$(tree)"; clean
go $one 4; win a1; go $two 3; win b1; win b2; old=$(cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json); touch /tmp/slow; off $two; wait_for written; crash; rm /tmp/slow; start 6
want "it dies in the middle of the change" "3@1=splith(b1 b2)  4@1=a1" "$(tree)"; on $two; settle; want "the windows it had already joined stay there, on the areas of that output" "13:3@1=splith(b1 b2)  14:4@1=a1" "$(tree)"; clean
# A primeira saía: a área da segunda, já renomeada, continua dela
fresh; start; go $one 3; win a1; go $two 4; win b1; old=$(cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json); touch /tmp/slow; off $one; wait_for written; sleep 0.8; crash; rm /tmp/slow; start 6
on $one; settle; want "it dies while the first output leaves" yes "$([[ " $(state) " == *" 14:4@2:b1 "* ]] && echo yes || state)"
off $one; settle; old=$(cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json); touch /tmp/slow; on $one; wait_for written; sleep 0.8; crash; rm /tmp/slow; start 6
want "or while it returns" yes "$([[ " $(state) " == *" 14:4@2:b1 "* ]] && echo yes || state)"; clean
# O arquivo de uma sessão mais velha, com o mesmo nome (o /run/user pode sobreviver ao logout), não vale
crash; file=$(ls "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json); python3 - "$file" <<'P'
import json, sys
data = json.load(open(sys.argv[1]))
data["session"] = "1-2-3"
json.dump(data, open(sys.argv[1], "w"))
P
start; go $one 3; want "a file of an older session does not count" "3@1 -" "$(at)"; : >"$conf"

# --- Dois monitores sem número de série voltam com as portas trocadas: a área nova abre na tela em uso
fresh; printf '%s A\n%s B\n' $one $two >/tmp/ident; start; go $one 1
m output $one disable, output $two disable; sleep 1; printf '%s B\n%s A\n' $one $two >/tmp/ident; m output $one enable, output $two enable; settle
go $one 5; want "ports swapped: a new area on the first port" "15:5@1 -" "$(at)"; go $two 6; want "and on the second" "6@2 -" "$(at)"
go $two 7; win b1; $ws move 8; sleep 0.5; want "a window taken to a new area" "8@2=b1" "$(tree)"; want "and the area in view stays" "7@2 -" "$(at)"; rm /tmp/ident; clean

echo "--- log"; cat /tmp/ws.log
echo "failures: $fails"
swaymsg exit; wait $sway_pid
[ "$fails" = 0 ]
