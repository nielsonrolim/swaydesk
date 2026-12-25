# O começo comum dos testes das áreas por monitor (headless-workspaces*.sh): o Sway com duas saídas, a barra e o aviso de mentira, e as
# funções que abrem janelas e leem o arranjo. Quem o inclui, depois do lib-wait.sh, abre o serviço.
export HOME=/tmp/ws-home XDG_RUNTIME_DIR=/tmp/ws-run
mkdir -p "$HOME/.config/swaydesk" "$HOME/.config/sway" /tmp/ws-bin && mkdir -m 700 "$XDG_RUNTIME_DIR" || exit 1
export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LC_ALL=C.UTF-8 PATH=/tmp/ws-bin:$PATH
conf=$HOME/.config/swaydesk/config.toml main=$HOME/.config/sway/config fails=0
# A barra e o aviso: o que foi chamado fica num arquivo. O aviso falha na primeira vez, como no login
# e o config que ela gravaria também. O busctl diz se há um servidor de notificações: no login, ainda não
cat >/tmp/ws-bin/bar <<'X'
#!/bin/sh
echo "$1" >>/tmp/ws-bar
mkdir -p "$HOME/.config/swaydesk/waybar"
cat "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json 2>/dev/null | python3 -c '
import json, sys
groups = json.loads(sys.stdin.read() or "{}").get("groups", [])
areas = {(str(n) if not g["group"] else "%d%d:%d" % (g["group"], n, n)): [g["output"]] for g in groups for n in range(1, 10)}
print("// Generated\n" + json.dumps({"sway/workspaces": {"persistent-workspaces": areas or {"1": []}}}))' >"$HOME/.config/swaydesk/waybar/config.jsonc"
X
printf '#!/bin/sh\necho "$2 $3" >>/tmp/ws-busctl; [ "$(wc -l </tmp/ws-busctl)" -gt 1 ]\n' >/tmp/ws-bin/busctl
printf '#!/bin/sh\necho x >>/tmp/ws-notices; [ "$(wc -l </tmp/ws-notices)" -gt 1 ]\n' >/tmp/ws-bin/notify-send
chmod +x /tmp/ws-bin/*
export SWAYDESK_WORKSPACES_BAR=/tmp/ws-bin/bar
: >/tmp/ws-bar; : >/tmp/ws-notices; : >/tmp/ws-busctl
cat >"$main" <<X
output HEADLESS-1 mode 1280x720 position 0 0
output HEADLESS-2 mode 1280x720 position 1280 0
X
sway -c "$main" >/tmp/sway.log 2>&1 &
sway_pid=$!
wait_sway
SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*) WAYLAND_DISPLAY=wayland-1
export SWAYSOCK WAYLAND_DISPLAY

m() { swaymsg -- "$@" >/dev/null; }
ws=swaydesk-workspaces
cat >/tmp/ws-win.py <<'X'
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import GLib, Gtk
GLib.set_prgname(sys.argv[1])
w = Gtk.Window()
w.connect("destroy", Gtk.main_quit)
w.show()
Gtk.main()
X
has() { state | tr ' :,' '\n' | grep -qx "$1"; }
win() { python3 /tmp/ws-win.py "$1" 2>/dev/null & wait_for has "$1"; }
# As janelas de cada área e a saída dela: "3@1:a1,a2"
state() {
  swaymsg -r -t get_tree | python3 -c '
import json, sys
def apps(n):
    return ([n["app_id"]] if n.get("app_id") else []) + [a for c in n["nodes"] + n["floating_nodes"] for a in apps(c)]
print(" ".join(sorted("%s@%s:%s" % (w["name"], o["name"][-1], ",".join(sorted(apps(w))))
                      for o in json.load(sys.stdin)["nodes"] if o["name"] != "__i3" for w in o["nodes"])))'
}
seen() {
  swaymsg -r -t get_workspaces | python3 -c '
import json, sys
print(" ".join(sorted(w["name"] + "*" * w["focused"] for w in json.load(sys.stdin) if w["visible"])))'
}
# A área com o foco e a saída dela: "13:3@2"
onto() { swaymsg -r -t get_workspaces | python3 -c 'import json, sys
print(*[w["name"] + "@" + w["output"][-1] for w in json.load(sys.stdin) if w["focused"]])'; }
want() { # want NOME ESPERADO OBTIDO
  if [ "$2" = "$3" ]; then echo "PASS: $1"; else echo "FAIL: $1"; echo "   want: $2"; echo "   got:  $3"; fails=$((fails + 1)); fi
}
# O arranjo das áreas com janelas: "3@1=splith(a1! tabbed(b1 b2)) ~f1", com ! na tela cheia e ~ nas flutuantes. O que tem um item
# só aparece como ele: na tela é o mesmo
tree() {
  swaymsg -r -t get_tree | python3 -c '
import json, sys
def show(n):
    full = "!" if n.get("fullscreen_mode") and n["type"] != "workspace" else ""
    if n.get("app_id"): return n["app_id"] + full
    inside = show(n["nodes"][0]) if len(n["nodes"]) == 1 else n["layout"] + "(" + " ".join(map(show, n["nodes"])) + ")"
    return inside + full + "".join(" ~" + show(c) for c in n["floating_nodes"])
print("  ".join(sorted("%s@%s=%s" % (w["name"], o["name"][-1], show(w)) for o in json.load(sys.stdin)["nodes"] if o["name"] != "__i3"
                       for w in o["nodes"] if w["nodes"] or w["floating_nodes"])))'
}
bars() { wc -l </tmp/ws-bar; }
settle() { sleep 5; }
