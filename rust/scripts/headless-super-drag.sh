#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar (o host vê os processos dele).
# O mouse com o Super não abre a grade de apps ao soltar a tecla, mesmo quando nada muda na tela (um clique, um
# arraste solto na mesma janela), e não deixa um botão preso no Sway: depois dele, o clique, o arrastar e soltar e a
# seleção de texto de um app funcionam. O sway-super e os atalhos do keys/base.conf são os de verdade; a sway-drawer é
# falsa. Nunca com o UID de quem usa o host: o sway-super dele esperaria pelos press daqui. Roda dentro do contêiner
# swaydesk-smoke:debian13, com o repositório em /repo e o swaydesk-vpointer em /bin:
#
#   docker run --rm --init --memory 2g --memory-swap 2g -u 64000:64000 \
#     -v $PWD:/repo:ro -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-calendar:/bin/swaydesk-calendar:ro \
#     swaydesk-smoke:debian13 timeout 300 /repo/rust/scripts/headless-super-drag.sh
#
# O SwayFX só sobe com a placa de vídeo: --device /dev/dri/renderD128. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg LANG=C.UTF-8 GDK_BACKEND=wayland GTK_A11Y=none GSK_RENDERER=cairo
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1
mkdir -p "$HOME/.local/bin" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
cp /repo/home/.local/bin/sway-super "$HOME/.local/bin/"
printf '#!/bin/sh\necho x >> /tmp/drawer\n' > "$HOME/.local/bin/sway-drawer"; chmod +x "$HOME/.local/bin/"*
printf '#!/bin/sh\ntouch /tmp/nag\n' > /tmp/swaynag; chmod +x /tmp/swaynag  # a barra de aviso do Sway
for tool in jq wtype python3 swaydesk-vpointer; do
  command -v $tool >/dev/null || { echo "FALHOU  falta o $tool na imagem"; exit 1; }
done

# O config do teste: só as linhas do base.conf que tratam do Super e do mouse, e as do usuário ($1) no 99-local.conf
mkdir -p "$HOME/.config/sway/config.d"
config() {
  { echo 'output * resolution 1280x720 position 0 0'; echo 'set $mod Mod4'; echo 'set $bin ~/.local/bin'
    echo 'swaynag_command /tmp/swaynag'; echo 'default_border none'; echo 'focus_follows_mouse no'
    grep -hE '^(bindsym|exec_always) .*sway-super|^floating_modifier' /repo/home/.config/sway/keys/base.conf
    echo 'include ~/.config/sway/config.d/*'; } > /tmp/config
  printf '%s\n' "${1:-}" > "$HOME/.config/sway/config.d/99-local.conf"
}
config
sway -d -c /tmp/config > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1; SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock); export SWAYSOCK
sway --version
wtype -s 3600000 -k F24 & keyboard=$!           # o seat precisa de um teclado e de um ponteiro o tempo todo
/bin/swaydesk-vpointer sleep 3600000 & mouse=$!
trap 'kill $keyboard $mouse 2>/dev/null; swaymsg -q exit' EXIT

# O app: faixas de 180 px. Botões do mouse; um texto; a origem (esquerda) e o destino (direita) de um arraste
cat > /tmp/app.py <<'P'
import sys, gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, GLib, GObject, Gtk
name = sys.argv[1]
def log(text):
    with open("/tmp/app.log", "a") as f: f.write(f"{name} {text}\n")
win = Gtk.Window(title=name, decorated=False); rows = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, homogeneous=True)
clicks = Gtk.Label(label="clicks"); gesture = Gtk.GestureClick(button=0); clicks.add_controller(gesture)
gesture.connect("pressed", lambda g, *a: log(f"press {g.get_current_button()}"))
gesture.connect("released", lambda g, *a: log(f"release {g.get_current_button()}"))
text = Gtk.TextView(); buffer = text.get_buffer(); buffer.set_text("some words to select with the mouse " * 8)
def selection(*_):  # e a desfaz depois: arrastar sobre um texto já selecionado arrastaria o texto
    if buffer.get_has_selection():
        log("selected"); GLib.timeout_add(450, lambda: buffer.place_cursor(buffer.get_start_iter()) and False)
buffer.connect("notify::has-selection", selection)
dnd = Gtk.Box(homogeneous=True); source, target = Gtk.Label(label="source"), Gtk.Label(label="target")
drag = Gtk.DragSource(); drag.connect("prepare", lambda *a: Gdk.ContentProvider.new_for_value("x")); source.add_controller(drag)
drop = Gtk.DropTarget.new(GObject.TYPE_STRING, Gdk.DragAction.COPY); target.add_controller(drop)
drop.connect("drop", lambda *a: log("dropped") or True)
dnd.append(source); dnd.append(target)
for w in (clicks, text, dnd, Gtk.Label()): rows.append(w)
loop = GLib.MainLoop(); win.connect("close-request", lambda w: loop.quit()); win.set_child(rows); win.present(); loop.run()
P
failed=0
check() { if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: %s (esperado: %s)\n' "$1" "$2" "$3"; failed=1; fi; }
windows() { swaymsg -t get_tree | jq -c '[recurse(.nodes[]?, .floating_nodes[]?) | select(.pid?) | [.name, .rect.x, .rect.y, .rect.width, .rect.height]] | sort'; }
count() { windows | jq length; }
has() { [ "$(count)" = "$1" ]; }
open() { local n; n=$(count); swaymsg -q exec "python3 /tmp/app.py $1"
  wait_for has $((n + 1)) || { echo "FALHOU  a janela $1 não abriu"; exit 1; }; sleep 0.7; }
grid() { if [ -e /tmp/drawer ]; then echo abriu; else echo nao; fi; }
app() { sort /tmp/app.log 2>/dev/null | tr '\n' ',' ; }
mouse() { /bin/swaydesk-vpointer --size 1280x720 "$@"; }
# drag BOTÃO X0 Y0 X1 Y1: aperta em um ponto e solta no outro
drag() { mouse move "$2" "$3" sleep 80 press "$1" sleep 120 move $((($2 + $4) / 2)) $((($3 + $5) / 2)) sleep 80 move "$4" "$5" sleep 120 release "$1" sleep 60; }
# holding "MODS" MS CMD...: CMD com o Super (e o MODS) apertado; MS é quanto ele fica
holding() {
  local mods=$1 ms=$2 args=(-P Super_L -M logo) end=(-m logo -p Super_L); shift 2
  [ "$mods" = shift ] && { args+=(-P Shift_L -M shift); end=(-m shift -p Shift_L "${end[@]}"); }
  rm -f /tmp/drawer /tmp/app.log
  wtype "${args[@]}" -s "$ms" "${end[@]}" & local keys=$!
  sleep 0.4; "$@"; wait $keys; sleep 0.6
}
# Depois de um gesto com o Super, o mouse comum do app da janela em x=$1, com $3 de largura (padrão 640)
# e o topo em $4 (padrão 0)
plain_mouse() {
  local to=$(($1 + ${3:-640} * 3 / 4)) y=${4:-0}
  rm -f /tmp/app.log
  mouse move $(($1 + 300)) $((90 + y)) sleep 80 click left sleep 100; check "$2: o clique comum chega uma vez" "$(app | sed 's/\b[a-f] //g')" "press 1,release 1,"
  rm -f /tmp/app.log; drag left $(($1 + 20)) $((188 + y)) $(($1 + 250)) $((190 + y)); sleep 0.6
  check "$2: a seleção de texto" "$(app | sed 's/\b[a-f] //g')" "selected,"
  rm -f /tmp/app.log
  mouse move $(($1 + 100)) $((450 + y)) sleep 80 press left sleep 100 move $(($1 + 130)) $((450 + y)) sleep 80 move $(($1 + 200)) $((450 + y)) sleep 150 \
    move $((to - 20)) $((450 + y)) sleep 100 move $to $((455 + y)) sleep 200 release left sleep 60; sleep 0.4
  check "$2: arrastar e soltar no app" "$(app | sed 's/\b[a-f] //g')" "dropped,"
}

open a; open b; swaymsg -q split none
start=$(windows)
rm -f /tmp/drawer; wtype -P Super_L -M logo -m logo -p Super_L; sleep 0.6; check "o toque no Super abre a grade" "$(grid)" abriu
plain_mouse 640 "antes de tudo"

holding "" 1300 mouse move 1000 90 sleep 80 click left; check "Super+clique: a grade" "$(grid)" nao
check "Super+clique não chega ao app" "$(app)" ""
plain_mouse 640 "depois do Super+clique"
holding "" 1300 mouse move 1000 90 sleep 80 click right; check "Super+clique direito: a grade" "$(grid)" nao
check "Super+clique direito não chega ao app" "$(app)" ""
plain_mouse 640 "depois do Super+clique direito"
holding "" 1500 drag left 1000 300 900 400; check "solta na mesma janela: a grade" "$(grid)" nao
check "solta na mesma janela: nada muda" "$(windows)" "$start"
plain_mouse 640 "depois do arraste"
holding shift 1500 drag left 1000 300 900 400; check "com o Shift também: a grade" "$(grid)" nao
plain_mouse 640 "depois do Super+Shift"

# Duas vezes seguidas, com o Super apertado o tempo todo: a janela vai e volta
twice() { drag left 1000 360 300 360; moved=$(windows); drag left 300 360 1000 360; }
holding "" 2600 twice; check "arrastar duas vezes: a primeira mexe" "$([ "$moved" != "$start" ] && echo sim)" sim
check "arrastar duas vezes: a segunda desfaz" "$(windows)" "$start"; check "arrastar duas vezes: a grade" "$(grid)" nao
plain_mouse 640 "depois de dois arrastes"
# O Super solto antes do botão
holding "" 1000 mouse move 1000 300 sleep 80 press left sleep 1000 move 900 400 sleep 120 release left; check "o Super solto antes do botão: a grade" "$(grid)" nao
plain_mouse 640 "depois do Super solto antes"
holding "" 1500 drag right 900 360 800 360; check "redimensionar mexe" "$([ "$(windows)" != "$start" ] && echo sim)" sim
check "redimensionar: a grade" "$(grid)" nao
holding "" 1300 mouse move 1000 90 sleep 80 click middle; check "Super+clique do meio: a grade" "$(grid)" nao

# Janela solta, a única, tela cheia e a área vazia
swaymsg -q '[title="^b$"] focus, floating enable, resize set 500 500, move position 100 100'; sleep 0.4; before=$(windows)
holding "" 1300 mouse move 300 200 sleep 80 click left; check "janela solta, clique: a grade" "$(grid)" nao
holding "" 1500 drag left 300 200 400 250; check "janela solta: o arraste mexe" "$([ "$(windows)" != "$before" ] && echo sim)" sim
before=$(windows); holding "" 1500 drag right 660 640 720 680
check "janela solta: redimensionar mexe" "$([ "$(windows)" != "$before" ] && echo sim)" sim
swaymsg -q '[title="^a$"] kill; [title="^b$"] floating disable'; wait_for has 1; sleep 0.4
holding "" 1500 drag left 600 300 700 300; check "uma janela só: a grade" "$(grid)" nao
swaymsg -q fullscreen enable; sleep 0.3
holding "" 1500 drag left 600 300 700 300; check "tela cheia: a grade" "$(grid)" nao
swaymsg -q fullscreen disable; plain_mouse 0 "depois da tela cheia" 1280
swaymsg -q '[title="^b$"] kill'; wait_for has 0; sleep 0.3
holding "" 1500 drag left 600 300 700 300; check "área vazia: a grade" "$(grid)" nao

# O atalho do próprio usuário (config.d/99-local.conf, lido depois) vale mais que o nosso, sem um aviso na tela
open c
for flags in "--border" "--whole-window" "--no-warn --whole-window" "--whole-window --inhibited" "--whole-window --inhibited --locked" "editado --locked"; do
  line="bindsym $flags \$mod+button1 exec touch /tmp/mine"
  # A nossa linha com uma ação a mais, que ainda avisa o sway-super
  [ "$flags" = "editado --locked" ] && line=$(sed -n 's|^\(bindsym --whole-window --inhibited --locked $mod+button1 .*\); exec|\1; exec touch /tmp/mine; exec|p' /repo/home/.config/sway/keys/base.conf)
  config "$line"; rm -f /tmp/mine /tmp/nag; swaymsg -q reload; sleep 0.8
  [ "$flags" = --border ] && swaymsg -q border normal 20 && sleep 0.3
  holding "" 1300 mouse move $([ "$flags" = --border ] && echo 5 || echo 600) 300 sleep 80 click left
  swaymsg -q border none
  check "atalho do usuário ($flags): o dele roda" "$([ -e /tmp/mine ] && echo sim)" sim
  # Uma cópia com as mesmas opções do nosso é um atalho repetido, e o próprio Sway avisa
  case $flags in *--locked) continue ;; esac
  check "atalho do usuário ($flags): sem aviso" "$([ -e /tmp/nag ] && echo barra)" ""
done
# Um atalho do usuário ao soltar o botão (--release), que o Sway só roda onde o clique não vai para um app (aqui, a
# área vazia). O clique devolvido conta dois botões e o dele não
# rodaria: o sway-super tira o nosso do caminho ao carregar o config
own_release() {  # own_release BOTÃO NOME LINHAS: o atalho dele roda?
  config "$3"; rm -f /tmp/mine /tmp/nag; swaymsg -q reload; sleep 1
  holding "" 1300 mouse move 600 300 sleep 80 click "$1"
  check "atalho do usuário ao soltar ($2)" "$([ -e /tmp/mine ] && echo sim)$([ -e /tmp/nag ] && echo ' barra')" sim
}
swaymsg -q '[title="^c$"] kill'; wait_for has 0; sleep 0.3
own_release middle "o do meio" 'bindsym --whole-window --release $mod+button2 exec touch /tmp/mine'
own_release left "o esquerdo" 'bindsym --whole-window --release $mod+button1 exec touch /tmp/mine'
own_release right "o direito" 'bindsym --release --whole-window Mod4+BTN_RIGHT exec touch /tmp/mine'
# Uma cópia de segurança do base.conf, que o Sway não carrega: não impede o dele, e sozinha não tira o nosso
mkdir -p "$HOME/.config/sway/keys"; cp /repo/home/.config/sway/keys/base.conf "$HOME/.config/sway/keys/base.conf.bak"
own_release left "com uma cópia do base.conf" 'bindsym --whole-window --release $mod+button1 exec touch /tmp/mine'
config; swaymsg -q reload; sleep 1
holding "" 1300 mouse move 600 300 sleep 80 click left; check "só a cópia do base.conf: a grade" "$(grid)" nao
rm "$HOME/.config/sway/keys/base.conf.bak"
own_release left "num bloco" 'bindsym --whole-window --release {
    $mod+button1 exec touch /tmp/mine
}'
own_release left "o botão numa variável" 'set $left button1
bindsym --whole-window --release $mod+$left exec touch /tmp/mine'
# Dois botões juntos, a começar pelo do meio
config 'bindsym --whole-window $mod+button2+button3 exec touch /tmp/mine'; rm -f /tmp/mine; swaymsg -q reload; sleep 1
holding "" 1500 mouse move 600 300 sleep 80 press middle sleep 80 press right sleep 80 release right release middle
check "atalho do usuário com dois botões" "$([ -e /tmp/mine ] && echo sim)" sim
# Só o botão do atalho dele sai: o outro continua avisando; e um atalho comentado não conta
config 'bindsym --whole-window --release $mod+button1 exec true'; swaymsg -q reload; sleep 1
holding "" 1300 mouse move 600 300 sleep 80 click right; check "o esquerdo é do usuário: o direito ainda não abre a grade" "$(grid)" nao
config '# bindsym --whole-window --release $mod+button1 exec true'; swaymsg -q reload; sleep 1
holding "" 1300 mouse move 600 300 sleep 80 click left; check "um atalho comentado não conta: a grade" "$(grid)" nao
config; swaymsg -q reload; sleep 0.8

# A tecla que move e redimensiona pode ser outra, ou nenhuma (Janelas, nas Configurações): o Super+clique volta a ser do
# app, que o recebe uma vez só, e a grade segue fechada
open f
for key in "Mod1 normal" none; do
  config "floating_modifier $key"; swaymsg -q reload; sleep 1; before=$(windows)
  holding "" 1300 mouse move 600 90 sleep 80 click left; check "floating_modifier $key, Super+clique: a grade" "$(grid)" nao
  check "floating_modifier $key, Super+clique: o app o recebe uma vez" "$(app)" "f press 1,f release 1,"
  holding "" 1300 mouse move 600 90 sleep 80 click right; check "floating_modifier $key, Super+clique direito: a grade" "$(grid)" nao
  check "floating_modifier $key, Super+clique direito: o app o recebe uma vez" "$(app)" "f press 3,f release 3,"
  check "floating_modifier $key: a janela não se mexe" "$(windows)" "$before"
  plain_mouse 0 "floating_modifier $key" 1280
  rm -f /tmp/drawer; wtype -P Super_L -M logo -m logo -p Super_L; sleep 0.6; check "floating_modifier $key: o toque no Super abre a grade" "$(grid)" abriu
done
config; swaymsg -q reload; swaymsg -q '[title="^f$"] kill'; wait_for has 0; sleep 0.8

# Outra vez o Super, logo depois de um arraste: com ele ainda apertado a grade não abre, e um toque rápido abre
open d; open e; swaymsg -q split none
for gap in 30 100 200 300; do
  rm -f /tmp/drawer
  wtype -P Super_L -M logo -s 1000 -m logo -p Super_L -s "$gap" -P Super_L -M logo -s 1500 -k F13 -m logo -p Super_L & keys=$!
  sleep 0.4; drag left 1000 300 900 400; sleep 1.2
  check "o Super de novo $gap ms depois de um arraste: a grade" "$(grid)" nao; wait $keys; sleep 0.4
done
rm -f /tmp/drawer
wtype -P Super_L -M logo -s 1000 -m logo -p Super_L -s 100 -P Super_L -M logo -s 50 -m logo -p Super_L & keys=$!
sleep 0.4; drag left 1000 300 900 400; wait $keys; sleep 0.8
check "um toque rápido depois de um arraste: a grade" "$(grid)" abriu

# Dois monitores: um arraste de um para o outro, e um que volta ao mesmo lugar no segundo
swaymsg -q create_output; second=$(swaymsg -t get_outputs | jq -r '.[].name' | tail -n 1)
swaymsg -q "output $second resolution 1280x720 position 1280 0"; sleep 0.8
wide() { /bin/swaydesk-vpointer --size 2560x720 "$@"; }
across() { wide move 1000 300 sleep 80 press left sleep 120 move 1400 320 sleep 80 move 1900 330 sleep 120 release left sleep 60; }
there() { windows | jq -c '[.[] | select(.[1] >= 1280) | .[0]]'; }
holding "" 1500 across; check "arraste para o outro monitor: a janela vai" "$(there)" '["e"]'
check "arraste para o outro monitor: a grade" "$(grid)" nao
before=$(windows)
holding "" 1500 wide move 1900 300 sleep 80 press left sleep 120 move 2000 340 sleep 120 release left sleep 60
check "no segundo monitor, solta no mesmo lugar: nada muda" "$(windows)" "$before"
check "no segundo monitor, solta no mesmo lugar: a grade" "$(grid)" nao
rm -f /tmp/app.log; wide move 1900 90 sleep 80 click left sleep 100
check "no segundo monitor, depois: o clique comum chega uma vez" "$(app)" "e press 1,e release 1,"
# Cada janela volta na sua área de trabalho: as duas lado a lado de novo
swaymsg -q "output $second unplug"; sleep 0.8; swaymsg -q '[title="^[de]$"] move container to workspace back'
swaymsg -q 'workspace back'; sleep 0.5
check "de volta a um monitor: as duas lado a lado" "$(windows | jq -c '[.[] | .[1:]] | sort')" '[[0,0,640,720],[640,0,640,720]]'
plain_mouse 640 "de volta a um monitor"

# Uma barra (layer-shell): ali o Sway não roda nenhum atalho de mouse, então a grade ainda abre (um limite dele, sem
# conferência do valor); o que importa é que nenhum botão fica preso
layer=$(ls /usr/lib/*/libgtk4-layer-shell.so.0 /usr/lib/libgtk4-layer-shell.so.0 2>/dev/null | head -n 1)
if [ -n "$layer" ] && python3 -c 'import gi; gi.require_version("Gtk4LayerShell", "1.0")' 2>/dev/null; then
  cat > /tmp/bar.py <<'P'
import gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import GLib, Gtk, Gtk4LayerShell as L
win = Gtk.Window(child=Gtk.Label(label="bar")); L.init_for_window(win); L.set_exclusive_zone(win, 40)
for edge in (L.Edge.TOP, L.Edge.LEFT, L.Edge.RIGHT): L.set_anchor(win, edge, True)
win.set_size_request(-1, 40); win.present(); GLib.MainLoop().run()
P
  top() { windows | jq '[.[][2]] | min'; }
  swaymsg -q exec "env LD_PRELOAD=$layer python3 /tmp/bar.py"
  lowered() { [ "$(top)" = 40 ]; }
  wait_for lowered; check "a barra do teste tem o lugar dela" "$(top)" 40; before=$(windows)
  plain_mouse 640 "com a barra" 640 40
  holding "" 1300 mouse move 600 20 sleep 80 click left; echo "nota    Super+clique na barra: a grade: $(grid)"
  plain_mouse 640 "depois do Super+clique na barra" 640 40
  holding "" 1500 drag left 600 20 700 400; echo "nota    um arraste que começa na barra: a grade: $(grid)"
  check "um arraste que começa na barra: nada muda" "$(windows)" "$before"
  plain_mouse 640 "depois do arraste na barra" 640 40
  pkill -u "$(id -u)" -f '^python3 /tmp/bar.py'; raised() { [ "$(top)" = 0 ]; }; wait_for raised

  # A grade de um toque anterior, lenta a aparecer (ou a sair), toma (ou larga) o teclado no meio de outro toque: nenhuma janela
  # fica com o foco, e o toque não se perde. Numa janela e num espaço vazio. A grade daqui anota-se como a de verdade, fecha com
  # um clique no fundo, e demora o que o /tmp/slow diz
  cat > /tmp/grid.py <<'P'
import os, gi
gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import GLib, Gtk, Gtk4LayerShell as L
shown = os.environ["XDG_RUNTIME_DIR"] + "/sway-drawer.shown"
win = Gtk.Window(child=Gtk.Label(label="grid")); L.init_for_window(win); L.set_layer(win, L.Layer.OVERLAY)
L.set_keyboard_mode(win, L.KeyboardMode.EXCLUSIVE)
for edge in (L.Edge.TOP, L.Edge.BOTTOM, L.Edge.LEFT, L.Edge.RIGHT): L.set_anchor(win, edge, True)
loop = GLib.MainLoop()
def hide(*_): win.set_visible(False); os.path.exists(shown) and os.unlink(shown); GLib.timeout_add(200, loop.quit)
click = Gtk.GestureClick(button=0); click.connect("released", hide); win.add_controller(click)
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, 10, hide)
win.present(); open(shown, "w").write(f"{os.getpid()}\n"); loop.run()
P
  cat > "$HOME/.local/bin/sway-drawer" <<P
#!/bin/sh
echo x >> /tmp/drawer; sleep "\$(cat /tmp/slow)"
pkill -USR1 -u "\$(id -u)" -f '^python3 /tmp/grid.py' || LD_PRELOAD=$layer exec python3 /tmp/grid.py
P
  taken() { [ "$(swaymsg -t get_tree | jq '[recurse(.nodes[]?, .floating_nodes[]?) | select(.focused)] | length')" = 0 ]; }
  given() { ! taken; }
  tap() { wtype -P Super_L -M logo -s 60 -m logo -p Super_L; }
  calls() { wc -l 2>/dev/null < /tmp/drawer; }
  held() {  # held CONDIÇÃO [COMANDO]: com o Super apertado, roda o comando e só solta a tecla com a condição valendo
    wtype -P Super_L -M logo -s 2300 -m logo -p Super_L & local keys=$!
    sleep 0.4; [ -z "${2:-}" ] || eval "$2"
    wait_for "$1" && kill -0 $keys || { echo "FALHOU  o teclado não mudou de dono a tempo ($1)"; failed=1; }
    wait $keys; sleep 0.5; }
  for where in "numa janela" "num espaço vazio"; do
    [ "$where" = "numa janela" ] || { swaymsg -q 'workspace empty'; sleep 0.4; }
    rm -f /tmp/drawer; echo 1.2 > /tmp/slow; tap; sleep 0.3; given || { echo "FALHOU  a grade não demorou"; failed=1; }
    held taken; check "a grade aparece no meio do toque, $where: o toque vale" "$(calls)" 2; wait_for given
    # Sem demora, abre outra vez; o toque que a fecha é que se atrasa
    echo 0 > /tmp/slow; sleep 0.5; tap; wait_for taken; sleep 0.3; rm -f /tmp/drawer
    echo 1.2 > /tmp/slow; tap; sleep 0.3; held given; check "a grade sai no meio do toque, $where: o toque vale" "$(calls)" 2; wait_for taken
    echo 0 > /tmp/slow; sleep 0.5; tap; wait_for given; sleep 0.5
  done
  swaymsg -q 'workspace back'; sleep 0.4
  tap; wait_for taken; sleep 0.3; rm -f /tmp/drawer
  held given "mouse move 600 600 sleep 80 click left"; check "Super+clique no fundo da grade: ela não abre outra vez" "$(calls)" ""

  # Um popup da barra, com o Super+clique na barra que o abre e o clique fora que o fecha
  if [ -x /bin/swaydesk-calendar ]; then
    sed 's/^win.set_size/click = Gtk.GestureClick(button=0); win.add_controller(click)\nimport subprocess; click.connect("released", lambda *a: subprocess.Popen(["swaydesk-calendar"]))\n&/' /tmp/bar.py > /tmp/bar2.py
    swaymsg -q exec "env LD_PRELOAD=$layer python3 /tmp/bar2.py"; wait_for lowered; sleep 0.5; rm -f /tmp/drawer
    held taken "mouse move 300 20 sleep 80 click left"; check "Super+clique que abre um popup da barra: a grade" "$(calls)" ""
    held given "mouse move 300 600 sleep 80 click left"; check "Super+clique que fecha um popup da barra: a grade" "$(calls)" ""
    pkill -u "$(id -u)" -f '^python3 /tmp/bar2.py'; wait_for raised
  else
    echo "nota    sem o swaydesk-calendar: os casos do popup da barra não rodaram"
  fi
  printf '#!/bin/sh\necho x >> /tmp/drawer\n' > "$HOME/.local/bin/sway-drawer"
else
  echo "nota    sem o Gtk4LayerShell nesta imagem: os casos da barra e da grade não rodaram"
fi

rm -f /tmp/drawer; wtype -P Super_L -M logo -m logo -p Super_L; sleep 0.6; check "no fim, o toque ainda abre a grade" "$(grid)" abriu
exit $failed
