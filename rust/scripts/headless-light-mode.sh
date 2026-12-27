#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Os modos Claro, Misto e Escuro dos componentes, ao vivo, na dock (swaydesk-dock) e na barra (swaydesk-topbar) num Sway
# headless, dentro do contêiner
# swaydesk-smoke:debian13:
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-dock:/bin/swaydesk-dock:ro \
#     -v <bin>/swaydesk-topbar:/bin/swaydesk-topbar:ro swaydesk-smoke:debian13 \
#     dbus-run-session -- /repo/rust/scripts/headless-light-mode.sh
# A config troca de tema e de light_components com as duas no ar, em todas as ordens entre os três modos, e a cor do fundo
# de cada uma é lida da tela. Sai com 1 se algo falhar.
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
mkdir -p "$HOME/.themes/Marca/gtk-4.0" "$HOME/.config/gtk-4.0"
printf 'label { color: #ff00ff; }\n' > "$HOME/.themes/Marca/gtk-4.0/gtk.css"
cp "$HOME/.themes/Marca/gtk-4.0/gtk.css" "$HOME/.themes/Marca/gtk-4.0/gtk-dark.css"
printf '[Settings]\ngtk-theme-name=Marca\n' > "$HOME/.config/gtk-4.0/settings.ini"
config() { printf '%s\n' "$@" > "$HOME/.config/swaydesk/config.toml"; }
config 'gtk_theme = "Claro"'
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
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
kill $dock $bar
if grep -iE 'critical|panic' /tmp/dock.log /tmp/topbar.log; then echo "FALHOU  erros no registro"; failed=1; fi
exit $failed
