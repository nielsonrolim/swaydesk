# O preparo dos testes headless da tampa (headless-displays-lid*.sh), com ". /repo/rust/scripts/lib-lid.sh": um Sway com dois monitores, em que
# a HEADLESS-1 faz de tela interna (SWAYDESK_INTERNAL_OUTPUT) e a tampa é de mentira (SWAYDESK_LID_ROOT). O shellcheck não vê quem usa isto.
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.config/sway/config.d" "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
export SWAYDESK_LID_ROOT=/tmp/lid SWAYDESK_INTERNAL_OUTPUT=HEADLESS-1
mkdir -p "$SWAYDESK_LID_ROOT/LID0"
printf 'output HEADLESS-1 resolution 1280x800 position 0 0\noutput HEADLESS-2 resolution 1024x768 position 1280 0\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /out/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
hold_keyboard
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"

failed=0
expect() {
  if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$3" "$2"; failed=1; fi
}
# "HEADLESS-1:0,0,1280x800 ...": as ligadas, com a posição e o tamanho lógico
layout() {
  swaymsg -r -t get_outputs | python3 -c 'import json,sys
print(" ".join(sorted("%s:%d,%d,%dx%d" % (o["name"], *(o["rect"][k] for k in ("x", "y", "width", "height"))) for o in json.load(sys.stdin) if o["active"])))'
}
is_layout() { [ "$(layout)" = "$1" ]; }
wait_layout() { wait_for is_layout "$1"; layout; }
key_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys
o=[o for o in json.load(sys.stdin) if o['name']=='$1'][0]
print(' '.join(x or 'Unknown' for x in (o['make'], o['model'], o['serial'])))"; }
k1=$(key_of HEADLESS-1) k2=$(key_of HEADLESS-2)
[ "$k1" = "$k2" ] && k1="$k1#HEADLESS-1" k2="$k2#HEADLESS-2"
profiles=$HOME/.config/swaydesk/displays.json
# O perfil do par: a posição da interna e a do monitor
write_profile() {
  python3 - "$profiles" "$k1" "$1" "$k2" "$2" <<'PY'
import json, sys
path, *pairs = sys.argv[1:]
outputs = {key: {"enabled": True, "position": [int(x), 0], "scale": 1.0, "transform": "normal", "adaptive_sync": False}
           for key, x in zip(pairs[::2], pairs[1::2])}
json.dump({"version": 1, "profiles": [{"outputs": outputs}]}, open(path, "w"))
PY
}
# O bindswitch do config do Sway: a tampa muda, e ele chama o apply
lid() { printf 'state:      %s\n' "$1" > "$SWAYDESK_LID_ROOT/LID0/state"; /bin/swaydesk-displays apply 2>>/out/apply.log; }
windows() { swaymsg -t get_tree | grep -c '"app_id": "org.swaydesktop.Displays"'; }
has_windows() { [ "$(windows)" = "$1" ]; }
keys() { wtype -k Shift_L "$@"; }  # o teclado virtual novo de cada wtype perde a primeira tecla

# O serviço, o app e o estado entre um caso e outro
both="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,1024x768" outer="HEADLESS-2:1280,0,1024x768"
pending=$XDG_RUNTIME_DIR/sway-displays-pending.json
conf=$HOME/.config/sway/config.d/90-displays.conf
start_daemon() { /bin/swaydesk-displays daemon 2>>/out/daemon.log & daemon=$!; sleep 1; }
stop_daemon() { kill $daemon 2>/dev/null; wait $daemon 2>/dev/null; }
close_app() { pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; wait_for has_windows 0; }
reset() {  # a tampa aberta, sem perfil, as duas ligadas no lugar
  close_app; rm -f "$profiles" "$conf" "$pending"
  lid open; swaymsg -q "output HEADLESS-1 enable position 0 0 scale 1, output HEADLESS-2 enable position 1280 0 scale 1"
  wait_layout "$both" > /dev/null; sleep 1
}
open_app() {  # com a escala do monitor em 1,5 e ainda sem Aplicar
  swaymsg -q focus output HEADLESS-2
  env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 &
  wait_for has_windows 1; sleep 1.5
  keys -k Tab -k Tab; sleep 0.3; keys -k Page_Up -k Page_Up; sleep 0.5
}
ask() { keys -M ctrl -k Return -m ctrl; wait_for has_windows 2; sleep 0.7; }
inner_on() { layout | grep -q HEADLESS-1; }
inner_off() { ! inner_on; }
steady() { sleep 2; layout; }  # o que fica, depois de o serviço agir
