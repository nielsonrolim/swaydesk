#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): rode com outro UID (-u 64000:64000), como o run-all-tests.sh.
# A dock de verdade e várias trocas da cor das pastas (swaydesk-theme set --folders), num Sway headless: o tema de
# ícones gerado alterna de nome, a dock se redesenha, e os ícones dos fixados não viram o glifo genérico. Roda dentro
# do swaydesk-smoke:debian13-gsettings (o gsettings com o dconf, para a troca chegar à dock), com o repositório em
# /repo, os binários em /bin e uma pasta gravável em /out (as capturas):
#
#   docker run --rm --memory 6g --memory-swap 6g -u 64000:64000 -e HOME=/tmp -v <passwd com o 64000>:/etc/passwd:ro \
#     -v $PWD:/repo:ro -v $PWD/rust/target/debian13/release/swaydesk-theme:/bin/swaydesk-theme:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-dock:/bin/swaydesk-dock:ro \
#     -v /tmp/out:/out swaydesk-smoke:debian13-gsettings /repo/rust/scripts/headless-dock-icons.sh
#
# Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg LANG=C.UTF-8 GTK_A11Y=none SWAY_SYSTEM_ICONS=/tmp/none
export XDG_DATA_DIRS=/tmp/share:/usr/local/share:/usr/share SWAY_DESKTOP_SHARE=/repo/home/.local/share/sway-desktop
mkdir -p "$HOME/.config/swaydesk" "$HOME/.config/sway-dock" "$HOME/.local/share/sway-dock" /tmp/share/applications \
  && mkdir -p -m 700 "$XDG_RUNTIME_DIR"

# Um Papirus de mentira: as pastas nas cores e um ícone de cor forte para cada app fixado
python3 - <<'PY'
import os
base = os.path.expanduser("~/.icons/Papirus")
os.makedirs(base + "/48x48/apps"); os.makedirs(base + "/48x48/places")
open(base + "/index.theme", "w").write("[Icon Theme]\nName=Papirus\nDirectories=48x48/apps,48x48/places\n\n"
    "[48x48/apps]\nSize=48\n\n[48x48/places]\nSize=48\n")
def svg(path, color):
    open(path, "w").write(f'<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="{color}"/></svg>')
for n in range(1, 6):
    svg(f"{base}/48x48/apps/pinned{n}.svg", "#e01010")
    open(f"/tmp/share/applications/app{n}.desktop", "w").write(
        f"[Desktop Entry]\nType=Application\nName=App {n}\nExec=sleep 100\nIcon=pinned{n}\n")
for color, hexa in (("blue", "#1010e0"), ("red", "#e01010"), ("green", "#10a010")):
    for name in (f"folder-{color}", f"folder-{color}-documents"):
        svg(f"{base}/48x48/places/{name}.svg", hexa)
# Como no Papirus: a folder.svg é um link para a da cor de fábrica, e as outras cores ao lado dela
places = base + "/48x48/places"
for name in ("folder", "folder-documents"):
    os.symlink(name.replace("folder", "folder-blue", 1) + ".svg", f"{places}/{name}.svg")
PY
printf 'app1\napp2\napp3\napp4\napp5\n' > "$HOME/.local/share/sway-dock/pinned"
mkdir -p "$HOME/.themes/Mint-Y-Dark-Teal/gtk-3.0"
printf '@define-color theme_bg_color #2f2f2f;\n@define-color theme_selected_bg_color #199ca8;\n' > "$HOME/.themes/Mint-Y-Dark-Teal/gtk-3.0/gtk.css"
printf 'gtk_theme = "Mint-Y-Dark-Teal"\nicon_theme = "Papirus"\naccent = "#199ca8"\nfolder_color = "blue"\naccent_auto = false\n' \
  > "$HOME/.config/swaydesk/config.toml"

export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1
printf 'output HEADLESS-1 resolution 1280x720\ndefault_border none\n' > /tmp/sway.conf
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
sway -c /tmp/sway.conf > /out/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)

failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
# Os pixels do vermelho dos ícones dos apps na tela
red() {
  grim -t ppm - | python3 -c '
import sys
d = sys.stdin.buffer.read().split(maxsplit=4)[4]
print(sum(1 for i in range(0, len(d) - 2, 3) if d[i] > 180 and d[i + 1] < 50 and d[i + 2] < 50))'
}
# O destaque troca junto, como no app Tema: a dock refaz a cor, e era aí que ela pegava os ícones no meio da troca
pick() {
  local accent="#1010e0"
  [ "$1" = red ] && accent="#c01818"
  [ "$1" = green ] && accent="#10a010"
  swaydesk-theme set Mint-Y-Dark-Teal --accent "$accent" --folders "$1" >> /out/theme.log 2>&1
}

pick blue
swaydesk-dock > /out/dock.log 2>&1 &
dock=$!
for _ in $(seq $ticks); do [ "$(red)" -gt 1000 ] && break; sleep 0.1; done
sleep 2
grim /out/dock-0.png
before=$(red)
[ "$before" -gt 1000 ] && ok "a dock sobe com os cinco ícones ($before)" || fail "a dock não desenhou os ícones ($before)"

# O que o dconf anuncia, do começo ao fim das trocas
gsettings monitor org.gnome.desktop.interface icon-theme > /out/anunciados.log 2>&1 &
monitor=$!
n=0
for color in red green blue red green blue; do
  n=$((n + 1))
  pick $color
  sleep 3
  grim "/out/dock-$n-$color.png"
  now=$(red)
  [ "$now" -ge $((before * 9 / 10)) ] && ok "troca $n ($color): os ícones seguem na dock ($now)" \
    || fail "troca $n ($color): a dock perdeu ícones ($now de $before)"
done
# Duas seguidas, sem pausa: vale a última, com os ícones certos
pick red; pick green
sleep 3
grim /out/dock-duas.png
now=$(red)
[ "$now" -ge $((before * 9 / 10)) ] && ok "duas trocas seguidas: os ícones seguem na dock ($now)" \
  || fail "duas trocas seguidas: a dock perdeu ícones ($now de $before)"
name=$(gsettings get org.gnome.desktop.interface icon-theme | tr -d "'")
grep -q 'pastas green' "$HOME/.local/share/icons/$name/index.theme" \
  && ok "o tema anunciado ($name) tem a cor da última troca" \
  || fail "o tema anunciado ($name) não tem a última cor: $(grep '^Comment' "$HOME/.local/share/icons/$name/index.theme" 2>&1)"

kill $monitor 2>/dev/null
grep -q hicolor /out/anunciados.log && fail "as trocas passaram pelo hicolor: os apps abertos piscam" \
  || ok "nenhuma troca passou pelo hicolor"
# A dock refeita enquanto o tema de ícones é outro (sem os ícones) os redesenha quando ele volta
gsettings set org.gnome.desktop.interface icon-theme hicolor
sleep 1
swaydesk-dock reload >> /out/dock.log 2>&1
sleep 1
without=$(red)
gsettings set org.gnome.desktop.interface icon-theme "$name"
sleep 2
grim /out/dock-refeita.png
now=$(red)
[ "$without" -lt 1000 ] && [ "$now" -ge $((before * 9 / 10)) ] && ok "a dock refeita sem os ícones os redesenha na volta ($now)" \
  || fail "a dock refeita sem os ícones não os redesenhou ($without no hicolor, $now na volta)"
kill $dock 2>/dev/null
grep -q "CRITICAL\|panicked" /out/dock.log && { fail "avisos no log da dock"; cat /out/dock.log; }
exit $failed
