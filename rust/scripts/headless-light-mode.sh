#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Os modos Claro, Misto e Escuro dos componentes, ao vivo, na dock (swaydesk-dock) e na barra (swaydesk-topbar) num Sway
# headless, dentro do contêiner
# swaydesk-smoke:debian13:
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-dock:/bin/swaydesk-dock:ro \
#     -v <bin>/swaydesk-topbar:/bin/swaydesk-topbar:ro swaydesk-smoke:debian13 \
#     dbus-run-session -- /repo/rust/scripts/headless-light-mode.sh
# A config troca de tema e de light_components com as duas no ar, em todas as ordens entre os três modos, e a cor do fundo
# de cada uma é lida da tela. No Misto, um tema GTK claro da sessão não chega a elas (usam o Adwaita), e um escuro
# fica; os ícones são sempre os da sessão. No swaydesk-smoke:debian13-gsettings, também a troca do tema da sessão com
# as duas no ar, com um portal de configurações de mentira. Também no Arch (swaydesk-smoke:arch), pelo
# run-all-tests.sh: o GTK de lá troca o tema de outro jeito. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.config/swaydesk" "$HOME/.local/share/sway-dock" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for theme in Claro:#f0f0f0 Escuro:#222226 Meio:#808080; do
  mkdir -p "$HOME/.themes/${theme%:*}/gtk-3.0"
  printf '@define-color theme_bg_color %s;\n' "${theme#*:}" > "$HOME/.themes/${theme%:*}/gtk-3.0/gtk.css"
done
# O tema da sessão pinta os rótulos de magenta (uma regra direta no rótulo vence a cor herdada do CSS dos componentes): no Claro o tema deles
# é o Adwaita claro, e a marca some; no Misto e no Escuro é o da sessão
mkdir -p "$HOME/.themes/Marca/gtk-4.0" "$HOME/.themes/Marca/gtk-3.0" "$HOME/.config/gtk-4.0"
printf 'label { color: #ff00ff; }\n' > "$HOME/.themes/Marca/gtk-4.0/gtk.css"
cp "$HOME/.themes/Marca/gtk-4.0/gtk.css" "$HOME/.themes/Marca/gtk-4.0/gtk-dark.css"
printf '@define-color theme_bg_color #222226;\n' > "$HOME/.themes/Marca/gtk-3.0/gtk.css"
# A mesma marca num tema claro, sem "Light" no nome
mkdir -p "$HOME/.themes/Outra/gtk-3.0"
cp -r "$HOME/.themes/Marca/gtk-4.0" "$HOME/.themes/Outra/"
printf '@define-color theme_bg_color #f0f0f0;\n' > "$HOME/.themes/Outra/gtk-3.0/gtk.css"
# Um tema de ícones da sessão com o ícone do app fixado na dock todo ciano
icons=$HOME/.local/share/icons/Ciano
mkdir -p "$icons/scalable/apps" "$HOME/.local/share/applications"
printf '[Icon Theme]\nName=Ciano\nDirectories=scalable/apps\n[scalable/apps]\nSize=48\nType=Scalable\nMinSize=8\nMaxSize=256\n' > "$icons/index.theme"
printf '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="#00ffff"/></svg>' > "$icons/scalable/apps/ciano-app.svg"
printf '[Desktop Entry]\nType=Application\nName=Ciano\nExec=true\nIcon=ciano-app\n' > "$HOME/.local/share/applications/ciano.desktop"
echo ciano > "$HOME/.local/share/sway-dock/pinned"
# Onde há o gsettings, ele vale mais que o settings.ini: os dois levam o tema, como o app Tema faz
if command -v gsettings >/dev/null; then
  export GSETTINGS_BACKEND=keyfile
  gsettings set org.gnome.desktop.interface icon-theme Ciano
fi
session() {
  printf '[Settings]\ngtk-theme-name=%s\ngtk-icon-theme-name=Ciano\n' "$1" > "$HOME/.config/gtk-4.0/settings.ini"
  ! command -v gsettings >/dev/null || gsettings set org.gnome.desktop.interface gtk-theme "$1"
}
session Marca
config() { printf '%s\n' "$@" > "$HOME/.config/swaydesk/config.toml"; }
config 'gtk_theme = "Claro"'
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
# Com o gsettings, o GTK recebe o tema pelo portal de configurações, como na sessão: a troca chega depois da do
# config.toml
if command -v gsettings >/dev/null; then
  [[ -n ${DBUS_SESSION_BUS_ADDRESS:-} ]] ||
    export DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address=1)
  python3 /repo/rust/scripts/fake-settings-portal.py /tmp/portal.ready > /tmp/portal.log 2>&1 &
  wait_for test -e /tmp/portal.ready ||
    { echo "FALHOU  o portal de mentira não subiu"; cat /tmp/portal.log; exit 1; }
fi
printf 'output * resolution 1280x720 bg #000000 solid_color\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
failed=0
# O fundo da dock (o meio da margem de baixo) e o da barra (um vão sem texto): preto sem elas, cinza escuro ou quase
# branco
look() {
  grim -g "$1 1x1" -t ppm - 2>/dev/null | python3 -c '
import sys
red = sys.stdin.buffer.read()[-3]
print("escuro" if 25 <= red <= 70 else "claro" if red >= 180 else "nada")'
}
DOCK=640,710 BAR=320,4
is() { [ "$(look $DOCK)" = "$1" ] && [ "$(look $BAR)" = "$1" ]; }
expect() {
  wait_for is "$2"
  sleep 0.5
  if is "$2"; then printf 'ok      %s\n' "$1"
  else printf 'FALHOU  %s: dock %s, barra %s, esperado %s\n' "$1" "$(look $DOCK)" "$(look $BAR)" "$2"; failed=1; fi
}
swaydesk-dock > /tmp/dock.log 2>&1 &
dock=$!
swaydesk-topbar > /tmp/topbar.log 2>&1 &
bar=$!
claro() { config 'gtk_theme = "Claro"' 'light_components = true'; }
misto() { config 'gtk_theme = "Claro"' 'light_components = false'; }
escuro() { config 'gtk_theme = "Escuro"' "light_components = $1"; }
# Se o canto dos workspaces na barra tem o magenta do tema da sessão
marked() {
  grim -g '0,0 320x26' -t ppm - 2>/dev/null | python3 -c '
import sys
d = sys.stdin.buffer.read().split(maxsplit=4)[4]
sys.exit(0 if any(d[i] > 200 and d[i + 1] < 80 and d[i + 2] > 200 for i in range(0, len(d), 3)) else 1)'
}
unmarked() { ! marked; }
theme_of() {  # nome, comando
  if wait_for "$2"; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s\n' "$1"; failed=1; fi
}
expect "quem atualiza com um tema claro fica no Misto" escuro
theme_of "no Misto, o tema GTK dos componentes é o da sessão" marked
claro;        expect "Misto para Claro" claro
theme_of "no Claro, o tema GTK dos componentes é o claro" unmarked
misto;        expect "Claro para Misto" escuro
theme_of "de volta ao Misto, o tema da sessão outra vez" marked
escuro false; expect "Misto para Escuro" escuro
claro;        expect "Escuro para Claro" claro
escuro true;  expect "Claro para Escuro: a chave ligada não muda um tema escuro" escuro
misto;        expect "Escuro para Misto" escuro
config 'gtk_theme = "Escuro"'; expect "quem atualiza com um tema escuro fica no Escuro" escuro
claro;        expect "de volta ao Claro" claro
config 'gtk_theme = "Meio"' 'light_components = true'; expect "um meio-tom fica escuro" escuro
# O ícone do app na dock é o do tema de ícones da sessão, com o tema GTK trocado ou não
cyan() {
  grim -g '440,660 400x60' -t ppm - 2>/dev/null | python3 -c '
import sys
d = sys.stdin.buffer.read().split(maxsplit=4)[4]
sys.exit(0 if any(d[i] < 80 and d[i + 1] > 200 and d[i + 2] > 200 for i in range(0, len(d), 3)) else 1)'
}
restart() {
  kill $dock $bar; wait $dock $bar 2>/dev/null
  swaydesk-dock >> /tmp/dock.log 2>&1 & dock=$!
  swaydesk-topbar >> /tmp/topbar.log 2>&1 & bar=$!
}
misto; expect "Misto, para as trocas do tema da sessão" escuro
theme_of "os ícones são os da sessão (tema GTK da sessão)" cyan
# Um tema GTK claro na sessão: os componentes escuros não o usam
session Outra; restart
misto;        expect "com um tema claro na sessão, Misto" escuro
theme_of "no Misto, um tema claro da sessão não chega aos componentes" unmarked
theme_of "os ícones seguem os da sessão sem o tema GTK dela" cyan
claro;        expect "tema claro: Misto para Claro" claro
theme_of "no Claro também não" unmarked
misto;        expect "tema claro: Claro para Misto" escuro
theme_of "nem de volta ao Misto" unmarked
session Nao-existe; restart
misto;        expect "com um tema que não existe" escuro
theme_of "um tema que não existe fica no Adwaita" unmarked
# Um tema escuro numa pasta do XDG_DATA_DIRS, onde o GTK também procura: fica
mkdir -p /tmp/data/themes/Longe
cp -r "$HOME/.themes/Marca/gtk-3.0" "$HOME/.themes/Marca/gtk-4.0" /tmp/data/themes/Longe/
data_dirs=${XDG_DATA_DIRS:-}
export XDG_DATA_DIRS=/tmp/data:/usr/local/share:/usr/share
session Longe; restart
misto;        expect "com um tema escuro no XDG_DATA_DIRS" escuro
theme_of "um tema escuro do XDG_DATA_DIRS chega aos componentes" marked
export XDG_DATA_DIRS=${data_dirs:-/usr/local/share:/usr/share}
# Com o gsettings (a imagem -gsettings), o tema da sessão troca com os componentes abertos, como pelo app Tema
if command -v gsettings >/dev/null; then
  session Outra; restart
  config 'gtk_theme = "Outra"' 'light_components = false'; expect "gsettings: Misto" escuro
  theme_of "gsettings: Misto sem o tema claro" unmarked
  session Marca; config 'gtk_theme = "Marca"'; expect "gsettings: Misto para Escuro" escuro
  theme_of "no Escuro, o tema escuro da sessão, mesmo sem 'Dark' no nome" marked
  session Outra; config 'gtk_theme = "Outra"'; expect "gsettings: Escuro para Misto" escuro
  theme_of "de volta ao Misto, sem o tema claro" unmarked
  config 'gtk_theme = "Outra"' 'light_components = true'; expect "gsettings: Misto para Claro" claro
  session Marca; config 'gtk_theme = "Marca"'; expect "gsettings: Claro para Escuro" escuro
  theme_of "do Claro para o Escuro, o tema da sessão" marked
  session Escuro; config 'gtk_theme = "Escuro"'; theme_of "de um tema escuro para outro, ao vivo" unmarked
  session Marca; config 'gtk_theme = "Marca"'; theme_of "e de volta ao primeiro" marked
  session Outra; config 'gtk_theme = "Outra"' 'light_components = true'; expect "gsettings: Escuro para Claro" claro
  theme_of "no Claro, sem o tema da sessão" unmarked
  config 'gtk_theme = "Outra"'; expect "gsettings: Claro para Misto" escuro
  theme_of "no Misto, sem o tema claro" unmarked
  theme_of "gsettings: os ícones seguem os da sessão" cyan
else
  echo "SKIP    a troca do tema da sessão com os componentes abertos (sem o gsettings)"
fi
kill $dock $bar
if grep -iE 'critical|panic' /tmp/dock.log /tmp/topbar.log; then echo "FALHOU  erros no registro"; failed=1; fi
exit $failed
