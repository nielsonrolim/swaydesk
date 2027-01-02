#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: um
# Sway ou uma janela esquecida confunde a sua sessão.
# As áreas por monitor (swaydesk-workspaces) junto com o swaydesk-displays: o foco que o Displays muda antes de desligar
# uma tela vai no mesmo pedido dos comandos (o Sway entrega os eventos colados ao da tela), e o serviço não o toma por
# escolha da pessoa. Ao religar, o teclado volta.
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-displays:/bin/swaydesk-displays:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces-displays.sh
set -u
# A glibc estraga a memória liberada: um foco puxado de volta à tela que vai sair derrubaria o Sway
export GLIBC_TUNABLES=glibc.malloc.tcache_count=0:glibc.malloc.perturb=165
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh

# Um disable num pedido à parte, que demora: com o foco à parte (como era), o teclado não voltava
cat >/tmp/ws-bin/swaymsg <<'S'
#!/bin/sh
case "$*" in *" disable"*) [ -n "${FROM_WS:-}" ] || [ ! -e /tmp/late ] || sleep 1 ;; esac
exec /usr/bin/swaymsg "$@"
S
chmod +x /tmp/ws-bin/swaymsg
one=HEADLESS-1 two=HEADLESS-2
go() { m focus output "$1"; $ws go "$2"; }
at() {
  echo "$(onto) $(swaymsg -r -t get_tree | python3 -c '
import json, sys
def leaf(n):
    inside = {c["id"]: c for c in n["nodes"] + n["floating_nodes"]}
    first = next(iter(n.get("focus") or []), None)
    return leaf(inside[first]) if first in inside else n.get("app_id") or "-"
print(leaf(json.load(sys.stdin)))')"
}
clean() { for i in 1 2; do for app in a1 b1 x1; do m "[app_id=$app] kill"; done; sleep 0.5; done; }
# O perfil que o apply usa: tudo ligado, menos a tela $1
profile() {
  python3 - "$HOME/.config/swaydesk/displays.json" "$1" <<'X'
import json, subprocess, sys
outputs = json.loads(subprocess.run(["swaymsg", "-r", "-t", "get_outputs"], capture_output=True, text=True).stdout)
key = lambda o: " ".join(o[k] or "Unknown" for k in ("make", "model", "serial"))
keys = [key(o) for o in outputs]
profile = {key(o) + ("#" + o["name"] if keys.count(key(o)) > 1 else ""):
           {"enabled": o["name"] != sys.argv[2], "position": [o["rect"]["x"], 0], "scale": 1.0, "transform": "normal",
            "adaptive_sync": False} for o in outputs}
json.dump({"version": 1, "profiles": [{"outputs": profile}]}, open(sys.argv[1], "w"))
X
}
# Fecha a tampa: o Displays desliga a primeira tela, devagar; depois ela volta
lid() {
  profile $one; touch /tmp/late; swaydesk-displays apply 2>>/tmp/apply.log; rm /tmp/late; sleep 5
  want "$1: a tela saiu" "2" "$(swaymsg -r -t get_outputs | python3 -c 'import json, sys
print(*[o["name"][-1] for o in json.load(sys.stdin) if o["active"]])')"
  m output $one enable; sleep 5
}

FROM_WS=1 $ws daemon 2>>/tmp/ws.log & sleep 3

go $two 3; win b1; go $one 4; sleep 1
want "área vazia: antes" "4@1 -" "$(at)"
lid "área vazia"; want "área vazia: o teclado volta à tela que era a em uso" "4@1 -" "$(at)"; clean

go $two 3; win b1; go $one 3; win x1; m '[app_id=x1] floating enable, sticky enable'; m '[app_id=x1] focus'; sleep 1
want "janela fixa: antes" "3@1 x1" "$(at)"
lid "janela fixa"; want "janela fixa: o teclado volta à tela que era a em uso (a fixa fica no monitor, como antes)" "@1 -" "$(at | sed 's/^[^@]*//')"; clean

[ "$fails" = 0 ]
