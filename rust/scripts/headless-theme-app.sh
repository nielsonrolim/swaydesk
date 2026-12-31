#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa o app Tema do Desktop (Rust e Python) num Sway headless, com o ponteiro virtual (swaydesk-vpointer).
# Roda dentro do contêiner swaydesk-smoke:debian13-qalc (o Copiar precisa do wl-paste), com o repositório em /repo, os binários em /bin e uma
# pasta gravável em /out (as capturas):
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro \
#     -v $PWD:/repo:ro -v $PWD/rust/target/debian13/release/swaydesk-theme-app:/bin/swaydesk-theme-app:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     -v /tmp/out:/out swaydesk-smoke:debian13-qalc /repo/rust/scripts/headless-theme-app.sh [rust|python]
#
# Temas falsos em ~/.themes: a família Mint-Y (escuro teal e azul, claro teal) e o Arc-Dark, de fora. Os
# casos: o app sobe com a versão pedida e o app_id certo; abrir de novo não abre outra janela; escolher o
# cartão do Arc-Dark e Aplicar grava o tema no config.toml, e a janela continua aberta. A cor do papel de parede
# (um vermelho liso, só na versão em Rust): o interruptor abre ligado (o padrão, sem a chave), e o Aplicar grava o vermelho com
# accent_auto = true; uma amostra (o azul) desliga o interruptor, e o Aplicar grava a cor com accent_auto = false;
# ligar de novo volta ao vermelho; o botão do tamanho do cursor aplica ao escolher (só na versão em Rust). Sem o arquivo
# do papel e sem a chave, o interruptor abre desligado. Os efeitos do SwayFX (só na versão em Rust): até aqui o app
# roda com SWAYDESK_SWAYFX=0 (o Sway puro); com o SwayFX
# 0.6 de mentira (e um swaymsg que conta os reloads), a seção aparece, e uma rajada de passos no campo dos cantos dá uma
# gravação e um reload só; no SwayFX 0.5, a linha das animações some (as capturas). Com o kitty e o btop falsos no
# PATH, a seção dos apps de fora mostra os dois, e o interruptor do kitty grava enabled.theme_apps.kitty (só na versão
# em Rust). Com o WezTerm, o Copiar do que falta no
# wezterm.lua, e o aviso conferido de novo quando a janela volta a ter o foco. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
impl=${1:-rust}
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" "$HOME/.local/share/wallpaper" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
theme() {  # nome, fundo, texto, destaque
  mkdir -p "$HOME/.themes/$1/gtk-3.0"
  printf '@define-color theme_bg_color %s;\n@define-color theme_fg_color %s;\n@define-color theme_selected_bg_color %s;\n' \
    "$2" "$3" "$4" > "$HOME/.themes/$1/gtk-3.0/gtk.css"
}
theme Mint-Y-Dark-Teal "#2f2f2f" "#dadada" "#199ca8"
theme Mint-Y-Dark-Blue "#2f2f2f" "#dadada" "#0c75de"
theme Mint-Y-Teal "#f0f0f0" "#303030" "#199ca8"
theme Arc-Dark "#383c4a" "#d3dae3" "#5294e2"
# Dois temas de ícones para a lista, com uma pasta cada (sem o Papirus: os casos de antes ficam como eram)
icons() {  # nome, cor da pasta
  mkdir -p "$HOME/.icons/$1/48x48/places"
  printf '[Icon Theme]\nName=%s\nDirectories=48x48/places\n\n[48x48/places]\nSize=48\nContext=Places\n' "$1" > "$HOME/.icons/$1/index.theme"
  printf '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect x="4" y="10" width="40" height="30" fill="%s"/></svg>\n' "$2" \
    > "$HOME/.icons/$1/48x48/places/folder.svg"
}
icons Adwaita "#3584e4"
icons Yaru "#e95420"
printf 'gtk_theme = "Mint-Y-Dark-Teal"\n' > "$HOME/.config/swaydesk/config.toml"
# O papel de parede: um PPM vermelho (#e25252, o red do Papirus) com o nome de sempre; o GdkPixbuf lê pelo conteúdo
python3 -c "import sys; sys.stdout.buffer.write(b'P6\n64 64\n255\n' + bytes([0xe2, 0x52, 0x52]) * 4096)" \
  > "$HOME/.local/share/wallpaper/current.jpg"

export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x1700\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
# O app é único pelo D-Bus da sessão (GtkApplication): sem barramento, cada um abriria a sua janela
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
trap 'kill $keeper 2>/dev/null' EXIT
sleep 0.5

failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
pointer() { /bin/swaydesk-vpointer --size 1280x1700 "$@"; }
shot() { grim "/out/theme-app-$impl-$1.png" 2>/dev/null; }
windows() { swaymsg -t get_tree | grep -c '"app_id": "org.swaydesktop.Theme"'; }
# Os modelos do sway-desktop-config: o binário copiado não está ao lado de um share/ (o install.sh liga)
# A lista de ícones só com os dois falsos: o tests/run-all-tests.sh monta o /usr/share/icons do host, e com o
# Papirus lá a lista ganha a linha da família no topo, e o clique na primeira linha cai nela
mkdir -p /tmp/no-system-icons
# O swaymsg que o app chama: o reload só fica anotado (no Sway puro do contêiner, as diretivas do SwayFX dariam erro de
# config); o resto vai ao de verdade
mkdir -p /tmp/fx-bin
printf '#!/bin/sh\nif [ "$1" = reload ]; then echo reload >> /tmp/reloads; exit 0; fi\nexec /usr/bin/swaymsg "$@"\n' > /tmp/fx-bin/swaymsg
chmod +x /tmp/fx-bin/swaymsg
swayfx=0 swayfx_version=
app() { env G_MESSAGES_DEBUG=swaydesk-theme-app G_DEBUG=fatal-criticals SWAYDESK_SWAYFX=$swayfx SWAYDESK_SWAYFX_VERSION=$swayfx_version PATH="/tmp/fx-bin:${APP_PATH:-$PATH}" SWAY_SYSTEM_ICONS=/tmp/no-system-icons SWAY_DESKTOP_SHARE=/repo/home/.local/share/sway-desktop SWAY_THEME_APP_IMPL=$impl "$HOME/.local/bin/sway-theme-app" >> /tmp/app.log 2>&1 & }

app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
if [ "$(windows)" != 1 ]; then
  fail "a janela não abriu"; cat /tmp/app.log; exit 1
fi
exe=$(readlink /proc/$pid/exe)
case "$impl:$exe" in rust:*swaydesk-theme-app|python:*python3*) ok "sobe com o app_id certo ($exe)" ;; *) fail "binário errado: $exe" ;; esac
shot 1-aberto
app; sleep 2
[ "$(windows)" = 1 ] && ok "abrir de novo não abre outra janela" || fail "abriu $(windows) janelas"

# A janela ocupa a tela (o Sway lado a lado), alta o bastante para a página inteira: os cliques são posições nela
swaymsg -t get_tree > /tmp/tree.json
python3 - > /tmp/rect <<'PY'
import json
def find(n):
    if n.get("app_id") == "org.swaydesktop.Theme":
        return n
    for c in n.get("nodes", []) + n.get("floating_nodes", []):
        f = find(c)
        if f:
            return f
r = find(json.load(open("/tmp/tree.json")))["rect"]
print(r["x"], r["y"], r["width"], r["height"])
PY
read -r wx wy ww wh < /tmp/rect
echo "janela: $wx $wy $ww $wh"
# O Arc-Dark é o terceiro cartão de tema, depois da família Mint-Y (a em uso) e do Adwaita
# No app em Python (GTK 3, congelado) ele é uma linha da lateral
if [ "$impl" = python ]; then arc="100 235"; else arc="640 560"; fi
read -r ax ay <<< "$arc"
pointer move $((wx + ax)) $((wy + ay)) sleep 100 click sleep 500
shot 2-arc
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100  # o Aplicar, à esquerda dos botões da janela
for _ in $(seq $ticks); do grep -q 'gtk_theme = "Arc-Dark"' "$HOME/.config/swaydesk/config.toml" && break; sleep 0.1; done
sleep 1
shot 3-aplicado
if grep -q 'gtk_theme = "Arc-Dark"' "$HOME/.config/swaydesk/config.toml"; then
  ok "Aplicar grava o tema no config.toml"
else
  fail "o tema não foi gravado: $(cat "$HOME/.config/swaydesk/config.toml")"
fi
[ "$(windows)" = 1 ] && ok "a janela continua aberta depois de aplicar" || fail "a janela fechou ao aplicar"

config() { cat "$HOME/.config/swaydesk/config.toml"; }
# Os casos da cor do papel só na versão em Rust: os cliques são posições na janela, e o layout do GTK 3 é outro (o
# app em Python é testado na VM)
if [ "$impl" = rust ]; then
# O interruptor abriu ligado: o Arc-Dark foi com a cor do papel
if config | grep -qx 'accent = "#e25252"' && config | grep -qx 'accent_auto = true'; then
  ok "com o interruptor ligado (o padrão), o Aplicar grava a cor do papel e accent_auto = true"
else
  fail "a cor do papel não foi gravada: $(config)"
fi
# A barra de aviso do Aplicar (no contêiner, o dconf falha) empurra o conteúdo para baixo: o X a fecha
close_info() { pointer move $((wx + ww - 23)) $((wy + 67)) sleep 100 click sleep 300; }
apply_and_wait() {  # o Aplicar; espera a linha no config.toml
  pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100
  for _ in $(seq $ticks); do config | grep -qx "$1" && break; sleep 0.1; done
  sleep 1
  close_info
}
close_info
# O azul do Adwaita é a segunda amostra, na linha do interruptor da cor do papel
pointer move $((wx + 353)) $((wy + 753)) sleep 100 click sleep 500
shot 4-azul
apply_and_wait 'accent_auto = false'
shot 5-azul-aplicado
if config | grep -qx 'accent = "#3584e4"' && config | grep -qx 'accent_auto = false'; then
  ok "escolher uma cor desliga o interruptor, e o Aplicar grava accent_auto = false"
else
  fail "a cor à mão não desligou o modo: $(config)"
fi
# Pelo teclado, a partir da amostra clicada: a seta leva o foco à seguinte (o indigo), e o espaço a escolhe
pointer move $((wx + 353)) $((wy + 753)) sleep 100 click sleep 300
# O teclado virtual nasce com o comando: a espera dá tempo de o app o ver
wtype -s 500 -k Right -s 200 -k space
shot 5b-teclado
sleep 0.5
apply_and_wait 'accent = "#5c6bc0"'
if config | grep -qx 'accent = "#5c6bc0"'; then
  ok "pelo teclado, a seta e o espaço escolhem a amostra seguinte"
else
  fail "o teclado não escolheu a amostra: $(config)"
fi
pointer move $((wx + 138)) $((wy + 753)) sleep 100 click sleep 500  # o interruptor
shot 6-auto-ligado
apply_and_wait 'accent_auto = true'
shot 7-auto-aplicado
if config | grep -qx 'accent = "#e25252"' && config | grep -qx 'accent_auto = true'; then
  ok "ligar o interruptor e Aplicar volta à cor do papel"
else
  fail "o interruptor não voltou à cor do papel: $(config)"
fi
# Reaberto no destaque padrão exato (que não é amostra), com o modo desligado: trocar só o tema mantém o padrão,
# em vez de gravar a amostra mais perto (darkcyan)
kill "$pid" 2>/dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
printf 'gtk_theme = "Mint-Y-Dark-Teal"\naccent = "#199ca8"\nfolder_color = ""\naccent_auto = false\n' > "$HOME/.config/swaydesk/config.toml"
app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
shot 8-padrao
pointer move $((wx + 640)) $((wy + 560)) sleep 100 click sleep 500  # o Arc-Dark
apply_and_wait 'gtk_theme = "Arc-Dark"'
shot 9-padrao-aplicado
if config | grep -qx 'accent = "#199ca8"' && config | grep -qx 'folder_color = ""' && config | grep -qx 'accent_auto = false'; then
  ok "reaberto no destaque padrão, trocar o tema mantém #199ca8 e as pastas na padrão"
else
  fail "o destaque padrão não ficou: $(config)"
fi
# A lista de ícones (Adwaita e Yaru, os dois falsos; o em uso é o Yaru, que a troca de tema achou na reserva):
# abrir, escolher o Adwaita (a primeira linha) e Aplicar grava só os ícones
# As faixas de ícones da lista só são lidas quando ela abre: fechada, ela mostra só o nome do tema
! grep -q 'icon strip of' /tmp/app.log \
  && ok "com a lista fechada, nenhuma faixa é montada" || fail "faixas montadas com a lista fechada: $(grep -o 'icon strip of .*' /tmp/app.log | sort | uniq -c)"
pointer move $((wx + 291)) $((wy + 929)) sleep 100 click sleep 600
grep -q 'icon strip of Yaru' /tmp/app.log && grep -q 'icon strip of Adwaita' /tmp/app.log \
  && ok "a lista aberta monta as faixas" || fail "a lista aberta não montou as faixas: $(grep -o 'icon strip of .*' /tmp/app.log | sort | uniq -c)"
shot 10-icones-lista
pointer move $((wx + 100)) $((wy + 979)) sleep 100 click sleep 500
apply_and_wait 'icon_theme = "Adwaita"'
shot 11-icones-aplicado
if config | grep -qx 'icon_theme = "Adwaita"' && config | grep -qx 'gtk_theme = "Arc-Dark"' && config | grep -qx 'accent = "#199ca8"' \
  && config | grep -qx 'accent_auto = false'; then
  ok "a lista de ícones troca só os ícones"
else
  fail "os ícones não foram gravados: $(config)"
fi
# O tamanho do cursor (sem tema de cursor no contêiner: os de reserva, 24/32/48/64): o botão do 48 (o terceiro)
# aplica sem o Aplicar, no config.toml e no seat gerado
pointer move $((wx + 1140)) $((wy + 901)) sleep 100 click sleep 500
for _ in $(seq $ticks); do config | grep -qx 'cursor_size = 48' && break; sleep 0.1; done
sleep 0.5
shot 13-cursor-aplicado
if config | grep -qx 'cursor_size = 48' && config | grep -qx 'icon_theme = "Adwaita"' \
  && grep -qx 'seat seat0 xcursor_theme default 48' "$HOME/.config/sway/config.d/00-cursor.conf"; then
  ok "o botão do cursor aplica o tamanho ao escolher, sem o Aplicar"
else
  fail "o tamanho do cursor não foi aplicado: $(config) / $(cat "$HOME/.config/sway/config.d/00-cursor.conf" 2>&1)"
fi
# Sem o arquivo do papel e sem a chave accent_auto (o app Tema instalado sozinho): o interruptor abre desligado, e
# o Aplicar de um tema não grava a cor de papel nenhum, nem o accent_auto (um papel que aparecer depois liga o modo)
kill "$pid" 2>/dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
rm -f "$HOME/.local/share/wallpaper/current.jpg"
printf 'gtk_theme = "Mint-Y-Dark-Teal"\n' > "$HOME/.config/swaydesk/config.toml"
app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
shot 14-sem-papel
pointer move $((wx + 640)) $((wy + 560)) sleep 100 click sleep 500  # o Arc-Dark
apply_and_wait 'gtk_theme = "Arc-Dark"'
shot 15-sem-papel-aplicado
if config | grep -qx 'gtk_theme = "Arc-Dark"' && ! config | grep -q '^accent_auto' && ! config | grep -q '#e25252'; then
  ok "sem papel e sem a chave, o interruptor abre desligado: o Aplicar não grava o modo (nem true nem false)"
else
  fail "sem papel, o modo ligou: $(config)"
fi
# Os apps de fora: com o kitty e o btop falsos no PATH, a seção mostra os dois, e o interruptor do kitty grava
# enabled.theme_apps.kitty sem o Aplicar. O pgrep acha o processo pelos dois nomes: o binário em Rust roda com o
# argv[0] do sway-theme-app, e só pelo swaydesk-theme-app o kill não fechava a janela (a reabertura só a ativava)
kill "$pid" 2>/dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
mkdir -p /tmp/fake-apps
printf '#!/bin/sh\nexit 0\n' > /tmp/fake-apps/kitty && chmod +x /tmp/fake-apps/kitty && cp /tmp/fake-apps/kitty /tmp/fake-apps/btop
APP_PATH=/tmp/fake-apps:$PATH app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
shot 16-apps-de-fora
pointer move $((wx + 686)) $((wy + 1138)) sleep 100 click sleep 500  # o interruptor do kitty (a seção no fim, depois de rolar)
for _ in $(seq $ticks); do config | grep -qx 'kitty = true' && break; sleep 0.1; done
shot 17-kitty-ligado
if config | grep -qx '\[enabled.theme_apps\]' && config | grep -qx 'kitty = true' && ! config | grep -q '^btop'; then
  ok "o interruptor do kitty grava enabled.theme_apps.kitty = true, e o do btop fica sem chave"
else
  fail "o interruptor do kitty não gravou: $(config)"
fi
# E já pinta o kitty, sem o Aplicar: o swaydesk-theme.conf com as cores e o include no kitty.conf
for _ in $(seq $ticks); do [ -s "$HOME/.config/kitty/swaydesk-theme.conf" ] && break; sleep 0.1; done
if grep -q '^background #' "$HOME/.config/kitty/swaydesk-theme.conf" 2>/dev/null \
    && grep -qx 'include swaydesk-theme.conf' "$HOME/.config/kitty/kitty.conf" 2>/dev/null; then
  ok "o interruptor do kitty escreve as cores na hora"
else
  fail "o interruptor do kitty não escreveu as cores: $(ls -la "$HOME/.config/kitty" 2>&1)"
fi
# Os componentes, sem o Aplicar: os cantos e a opacidade gravam a chave; desligar a opacidade a tira
rm -f /tmp/reloads
pointer move $((wx + 594)) $((wy + 1113)) sleep 100 click sleep 100
for _ in $(seq $ticks); do [ -s /tmp/reloads ] && break; sleep 0.1; done
sleep 1
pointer move $((wx + 594)) $((wy + 1145)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -qx 'component_opacity = 90' && break; sleep 0.1; done
sleep 2
shot 17-componentes
if config | grep -qx 'corners = "square"' && config | grep -qx 'component_opacity = 90' && [ -s /tmp/reloads ] \
  && grep -q 'window#waybar:not(.no-opacity) { background: rgba(56, 60, 74, 0.90); }' "$HOME/.config/waybar/accent.css"; then  # o fundo do Arc-Dark
  ok "os cantos e a opacidade gravam as chaves, recarregam o Sway e mudam a barra"
else
  fail "os componentes: $(config) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
pointer move $((wx + 594)) $((wy + 1145)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -q '^component_opacity' || break; sleep 0.1; done
sleep 1
pointer move $((wx + 594)) $((wy + 1113)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -qx 'corners = "round"' && break; sleep 0.1; done
sleep 1
# Com o Arc-Dark a barra segue com o fundo do tema, mesmo sem o component_opacity
if ! config | grep -q '^component_opacity' && config | grep -qx 'corners = "round"' \
  && grep -q 'window#waybar:not(.no-opacity) { background: rgba(56, 60, 74, 0.90); }' "$HOME/.config/waybar/accent.css"; then
  ok "desligar a opacidade tira a chave, e os cantos voltam a redondos"
else
  fail "os componentes não voltaram: $(config)"
fi
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500  # a nota dos componentes cresceu a página
# Um config.toml que não se lê (sem permissão): o clique no btop não grava, e o interruptor volta a desligado
chmod 000 "$HOME/.config/swaydesk/config.toml"
pointer move $((wx + 686)) $((wy + 1170)) sleep 100 click sleep 800  # o interruptor do btop
shot 18-btop-sem-leitura
grim -t ppm /tmp/btop.ppm 2>/dev/null
chmod 644 "$HOME/.config/swaydesk/config.toml"
# Ligado, a metade esquerda do interruptor tem o destaque; desligado, é cinza (os três canais perto)
if ! config | grep -q '^btop' && python3 - /tmp/btop.ppm $((wx + 674)) $((wy + 1170)) <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
parts = data.split(maxsplit=4)
w, pixels = int(parts[1]), parts[4]
x, y = int(sys.argv[2]), int(sys.argv[3])
r, g, b = pixels[(y * w + x) * 3:(y * w + x) * 3 + 3]
raise SystemExit(0 if max(r, g, b) - min(r, g, b) < 24 else 1)
PY
then
  ok "sem ler o config, o interruptor do btop volta a desligado e nada é gravado"
else
  fail "o interruptor do btop ficou ligado ou gravou: $(config)"
fi
fi
# Os efeitos do SwayFX, no 0.6 de mentira: a seção aparece abaixo do cursor
reopen() {  # fecha o app e o abre de novo
  kill "$pid" 2>/dev/null
  for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
  app
  for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
  sleep 1.5
  pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
}
# A barra desenhada na prévia grande (um ponto dela sem texto): clara ou escura
preview_bar() {
  sleep 0.5
  grim -t ppm /tmp/bar.ppm 2>/dev/null
  python3 - /tmp/bar.ppm 450 105 "$1" <<'PY'
import re, sys
data = open(sys.argv[1], "rb").read()
m = re.match(rb"P6\s+(\d+)\s+(\d+)\s+(\d+)\s", data)
i = m.end() + 3 * (int(sys.argv[3]) * int(m[1]) + int(sys.argv[2]))
light = sum(data[i:i + 3]) > 3 * 128
print(tuple(data[i:i + 3]))
sys.exit(0 if light == (sys.argv[4] == "clara") else 1)
PY
}
if [ "$impl" = rust ]; then
# Claro e Misto pelos botões do Estilo, com o Aplicar
printf 'gtk_theme = "Mint-Y-Dark-Teal"\n' > "$HOME/.config/swaydesk/config.toml"
reopen
pointer move $((wx + 983)) $((wy + 122)) sleep 100 click sleep 500  # o Claro (o primeiro cartão do Estilo)
apply_and_wait 'light_components = true'
shot 19-claro
preview_bar clara && ok "no Claro, a barra da prévia fica clara" || fail "no Claro, a barra da prévia não ficou clara"
if config | grep -qx 'light_components = true' && config | grep -qx 'gtk_theme = "Mint-Y-Teal"'; then
  ok "o Claro e o Aplicar gravam o tema claro com os componentes claros"
else
  fail "o Claro não foi gravado: $(config)"
fi
pointer move $((wx + 983)) $((wy + 242)) sleep 100 click sleep 500  # o Misto
apply_and_wait 'light_components = false'
shot 20-misto
preview_bar escura && ok "no Misto, a barra da prévia fica escura" || fail "no Misto, a barra da prévia não ficou escura"
if config | grep -qx 'light_components = false' && config | grep -qx 'gtk_theme = "Mint-Y-Teal"'; then
  ok "o Misto e o Aplicar deixam o tema claro e os componentes escuros"
else
  fail "o Misto não foi gravado: $(config)"
fi
printf 'gtk_theme = "Arc-Dark"\n\n# os efeitos\n[effects]\ncorner_radius = 10  # os cantos\n' > "$HOME/.config/swaydesk/config.toml"
swayfx=1 swayfx_version=0.6
reopen
shot 16-efeitos
rm -f /tmp/reloads
# Cinco passos da roda sobre o campo dos cantos, de uma vez: a espera de 300 ms junta tudo numa aplicação
pointer move $((wx + 1150)) $((wy + 1269)) sleep 100 scroll -5 sleep 100
for _ in $(seq $ticks); do config | grep -q '^corner_radius = 15' && break; sleep 0.1; done
sleep 1
shot 17-efeitos-aplicado
if config | grep -qx 'corner_radius = 15  # os cantos' && config | grep -qx '# os efeitos' \
  && grep -qx 'corner_radius 15' "$HOME/.config/sway/config.d/10-effects.conf" && [ "$(cat /tmp/reloads 2>/dev/null | wc -l)" = 1 ]; then
  ok "no SwayFX, a rajada nos cantos grava uma vez, com o comentário, e recarrega o Sway uma vez só"
else
  fail "os efeitos: $(config) / $(cat "$HOME/.config/sway/config.d/10-effects.conf" 2>&1) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
swayfx_version=0.5
reopen
shot 18-efeitos-swayfx-05
fi
# Com uma cor própria o "Mais cores" abre com o campo do hex
if [ "$impl" = rust ]; then
wallpaper() { python3 -c "import sys; sys.stdout.buffer.write(b'P6\n64 64\n255\n' + bytes([$1, $2, $3]) * 4096)" > "$HOME/.local/share/wallpaper/current.jpg"; }
wallpaper 226 82 82
swayfx=0
printf 'gtk_theme = "Arc-Dark"\naccent = "#7a3b8f"\naccent_auto = false\n' > "$HOME/.config/swaydesk/config.toml"
reopen
shot 19-cor-propria
# Um hex digitado pela metade fica quando o config muda por fora; completo, vale sem o Enter
pointer move $((wx + 212)) $((wy + 833)) sleep 100 click sleep 300
wtype -s 500 -M ctrl -k a -m ctrl -s 100 '#1a2b'
sleep 0.3
echo '# mudou por fora' >> "$HOME/.config/swaydesk/config.toml"
sleep 1
wtype -s 500 '3c'
sleep 0.5
shot 20-hex
apply_and_wait 'accent = "#1a2b3c"'
if config | grep -qx 'accent = "#1a2b3c"'; then
  ok "o hex digitado não se perde com o config mudando, e o Aplicar o usa sem o Enter"
else
  fail "o hex digitado se perdeu: $(config)"
fi
# O papel trocado com a janela aberta chega à prévia
wallpaper 82 226 82
echo '# outro papel' >> "$HOME/.config/swaydesk/config.toml"
sleep 1.5
shot 21-papel-trocado
grim -t ppm /tmp/papel.ppm 2>/dev/null
if python3 - /tmp/papel.ppm 600 420 <<'PY'
import sys
data = open(sys.argv[1], "rb").read()
parts = data.split(maxsplit=4)
w, pixels = int(parts[1]), parts[4]
x, y = int(sys.argv[2]), int(sys.argv[3])
r, g, b = pixels[(y * w + x) * 3:(y * w + x) * 3 + 3]
raise SystemExit(0 if g > 150 and r < 130 else 1)
PY
then
  ok "a prévia segue o papel trocado com a janela aberta"
else
  fail "a prévia ficou com o papel antigo"
fi
fi
# As linhas que faltam no wezterm.lua: à vista desde a abertura, com o Copiar; com elas no arquivo, o aviso some (as capturas)
if [ "$impl" = rust ]; then
swayfx=0 swayfx_version=
printf 'gtk_theme = "Arc-Dark"\n[enabled.theme_apps]\nwezterm = true\n' > "$HOME/.config/swaydesk/config.toml"
rm -f /tmp/fake-apps/*; printf '#!/bin/sh\nexit 0\n' > /tmp/fake-apps/wezterm; chmod +x /tmp/fake-apps/wezterm
hold_keyboard  # sem um teclado, o GTK não dá a janela por ativa
trap 'kill $keeper $keyboard 2>/dev/null' EXIT  # o hold_keyboard troca o trap de cima
APP_PATH=/tmp/fake-apps:$PATH reopen
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
shot 22-wezterm-linhas
lua=$HOME/.config/wezterm/wezterm.lua
mkdir -p "${lua%/*}"
copy() { pointer move $((wx + 689)) $((wy + 1353)) sleep 100 click sleep 300; }
away_and_back() { swaymsg -q workspace longe; sleep 0.5; swaymsg -q workspace back_and_forth; sleep 0.8; }
copy
shot 23-wezterm-copiado
timeout 5 wl-paste -n > "$lua"
if [ "$(sed -n 1p "$lua")" = "local wezterm = require 'wezterm'" ] && grep -qx 'config.color_scheme = "Swaydesk"' "$lua" \
  && grep -q '^pcall(function() .* end)$' "$lua" && [ "$(tail -n 1 "$lua")" = "return config" ]; then
  ok "sem o wezterm.lua, o Copiar dá um arquivo inteiro"
else
  fail "o Copiar do WezTerm: $(cat "$lua")"
fi
# De volta à janela com o arquivo gravado, o aviso some: o clique no lugar do Copiar não copia mais
away_and_back
shot 24-wezterm-completo
wl-copy marca; copy
if [ "$(timeout 5 wl-paste -n)" = marca ]; then ok "o aviso do WezTerm some quando a janela volta a ter o foco"; else fail "o aviso do WezTerm ficou, com o arquivo já completo"; fi
# Um arquivo sem a variável config: só a explicação, sem o Copiar (a captura)
printf 'return {\n  font_size = 12,\n}\n' > "$lua"
away_and_back
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
shot 25-wezterm-sem-config
fi
grep -q "CRITICAL\|Traceback\|panicked" /tmp/app.log && { fail "avisos no log"; cat /tmp/app.log; }
kill "$pid" 2>/dev/null
exit $failed
