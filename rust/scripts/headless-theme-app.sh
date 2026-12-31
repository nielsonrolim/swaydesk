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
# ligar de novo volta ao vermelho; o tamanho do cursor, os apps de fora, os componentes e os efeitos só marcam e
# vão no Aplicar; fechar com pendência descarta, e fechar durante o Aplicar deixa o trabalho terminar. Sem o arquivo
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
printf '#!/bin/sh\nif [ "$1" = reload ]; then [ -e /tmp/fail-reload ] && exit 1; [ -e /tmp/slow-reload ] && sleep 3; echo reload >> /tmp/reloads; exit 0; fi\nexec /usr/bin/swaymsg "$@"\n' > /tmp/fx-bin/swaymsg
chmod +x /tmp/fx-bin/swaymsg
swayfx=0 swayfx_version=
app() { env ${APP_GSETTINGS:+SWAY_THEME_GSETTINGS=$APP_GSETTINGS} ${APP_LANG:+LANG=$APP_LANG LANGUAGE=es SWAY_I18N_LOCALEDIR=/repo/home/.local/share/locale} G_MESSAGES_DEBUG=swaydesk-theme-app G_DEBUG=fatal-criticals SWAYDESK_SWAYFX=$swayfx SWAYDESK_SWAYFX_VERSION=$swayfx_version PATH="/tmp/fx-bin:${APP_PATH:-$PATH}" SWAY_SYSTEM_ICONS=/tmp/no-system-icons SWAY_DESKTOP_SHARE=/repo/home/.local/share/sway-desktop SWAY_THEME_APP_IMPL=$impl "$HOME/.local/bin/sway-theme-app" >> /tmp/app.log 2>&1 & }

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
# wy+74: dentro do × com a barra de uma a três linhas
# Os pixels do botão Aplicar: o mesmo resumo quando ele está apagado ou aceso (com o ponteiro fora dele)
apply_state() { sleep 0.5; grim -g "$((wx + ww - 205)),$((wy + 10)) 70x24" -t ppm - | md5sum; }
close_info() { pointer move $((wx + ww - 23)) $((wy + 74)) sleep 100 click sleep 300; }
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
# O tamanho do cursor (sem tema de cursor no contêiner: os de reserva, 24/32/48/64): o botão do 48 (o terceiro) só
# marca; o Aplicar grava no config.toml e no seat gerado
pointer move $((wx + 1140)) $((wy + 901)) sleep 100 click sleep 1500
shot 13-cursor-marcado
if ! config | grep -q '^cursor_size'; then
  ok "escolher o tamanho do cursor não grava nada antes do Aplicar"
else
  fail "o cursor foi gravado sem o Aplicar: $(config)"
fi
apply_and_wait 'cursor_size = 48'
shot 13-cursor-aplicado
if config | grep -qx 'cursor_size = 48' && config | grep -qx 'icon_theme = "Adwaita"' \
  && grep -qx 'seat seat0 xcursor_theme default 48' "$HOME/.config/sway/config.d/00-cursor.conf"; then
  ok "o Aplicar grava e aplica o tamanho do cursor"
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
# enabled.theme_apps.kitty no Aplicar. O pgrep acha o processo pelos dois nomes: o binário em Rust roda com o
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
sleep 1
shot 17-kitty-marcado
if ! config | grep -q '^kitty' && [ ! -e "$HOME/.config/kitty/swaydesk-theme.conf" ]; then
  ok "o interruptor do kitty só marca: nada gravado nem pintado antes do Aplicar"
else
  fail "o kitty mudou sem o Aplicar: $(config)"
fi
mkdir -p "$HOME/.config/kitty/kitty.conf"  # uma pasta no lugar do arquivo: pintar o kitty falha
apply_and_wait 'kitty = true'
rmdir "$HOME/.config/kitty/kitty.conf"
shot 17-kitty-falhou
apply_and_wait 'include swaydesk-theme.conf'  # nada novo marcado: o Aplicar segue ativo para tentar de novo
for _ in $(seq $ticks); do grep -qsx 'include swaydesk-theme.conf' "$HOME/.config/kitty/kitty.conf" && break; sleep 0.1; done
shot 17-kitty-ligado
if config | grep -qx '\[enabled.theme_apps\]' && config | grep -qx 'kitty = true' && ! config | grep -q '^btop' \
  && grep -q '^background #' "$HOME/.config/kitty/swaydesk-theme.conf" 2>/dev/null \
  && grep -qx 'include swaydesk-theme.conf' "$HOME/.config/kitty/kitty.conf" 2>/dev/null; then
  ok "o Aplicar grava enabled.theme_apps.kitty = true e pinta o kitty; o btop fica sem chave"
else
  fail "o kitty no Aplicar: $(config) / $(ls -la "$HOME/.config/kitty" 2>&1)"
fi
# Os componentes: marcar não grava nem recarrega; o Aplicar grava os dois juntos, com um reload só
rm -f /tmp/reloads
pointer move $((wx + 600)) $((wy + 400)) sleep 300
apagado=$(apply_state)
pointer move $((wx + 594)) $((wy + 1113)) sleep 100 click sleep 700
pointer move $((wx + 594)) $((wy + 1145)) sleep 100 click sleep 1500
shot 17-componentes-marcados
if ! config | grep -q '^corners\|^component_opacity' && [ ! -s /tmp/reloads ]; then
  ok "os cantos e a opacidade só marcam: sem gravar nem recarregar"
else
  fail "os componentes mudaram sem o Aplicar: $(config) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
touch /tmp/fail-reload
apply_and_wait 'component_opacity = 90'
rm -f /tmp/fail-reload
shot 17-reload-falhou
pointer move $((wx + 600)) $((wy + 400)) sleep 300
[ "$(apply_state)" != "$apagado" ] && ok "com o reload falhando, o Aplicar segue aceso" || fail "o Aplicar apagou com o reload falhando"
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100  # de novo, sem mudar nada
for _ in $(seq $ticks); do [ -s /tmp/reloads ] && break; sleep 0.1; done
sleep 1
close_info
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
shot 17-componentes
if [ "$(apply_state)" = "$apagado" ]; then
  ok "a nova tentativa que dá certo não deixa nada pendente"
else
  fail "depois da nova tentativa o Aplicar segue aceso"
fi
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 1500  # apagado: não recarrega de novo
pointer move $((wx + 600)) $((wy + 400)) sleep 300
if config | grep -qx 'corners = "square"' && config | grep -qx 'component_opacity = 90' && [ "$(cat /tmp/reloads 2>/dev/null | wc -l)" = 1 ] \
  && grep -q 'window#waybar:not(.no-opacity) { background: rgba(56, 60, 74, 0.90); }' "$HOME/.config/waybar/accent.css"; then  # o fundo do Arc-Dark
  ok "o Aplicar grava os cantos e a opacidade; com o reload falhando, ficam marcados, e o segundo Aplicar recarrega"
else
  fail "os componentes: $(config) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
pointer move $((wx + 594)) $((wy + 1145)) sleep 100 click sleep 700
pointer move $((wx + 594)) $((wy + 1113)) sleep 100 click sleep 700
apply_and_wait 'corners = "round"'
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
if ! config | grep -q '^component_opacity' && config | grep -qx 'corners = "round"'; then
  ok "desligar a opacidade tira a chave, e os cantos voltam a redondos"
else
  fail "os componentes não voltaram: $(config)"
fi
# Desfazer à mão: o btop ligado e desligado de novo não deixa nada a aplicar
cp "$HOME/.config/swaydesk/config.toml" /tmp/config.antes
rm -f /tmp/reloads
pointer move $((wx + 686)) $((wy + 1170)) sleep 100 click sleep 500
pointer move $((wx + 686)) $((wy + 1170)) sleep 100 click sleep 500
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 1500  # o Aplicar, inativo
if cmp -s /tmp/config.antes "$HOME/.config/swaydesk/config.toml"; then
  ok "ligar e desligar de volta não deixa nada a aplicar"
else
  fail "gravou sem mudança: $(config)"
fi
# Fechar com pendência descarta sem perguntar
pointer move $((wx + 686)) $((wy + 1170)) sleep 100 click sleep 700
shot 18-btop-marcado
swaymsg '[app_id="org.swaydesktop.Theme"] kill' > /dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && ! kill -0 "$pid" 2>/dev/null && break; sleep 0.1; done
if cmp -s /tmp/config.antes "$HOME/.config/swaydesk/config.toml" && [ "$(windows)" = 0 ]; then
  ok "fechar com pendência descarta, sem gravar"
else
  fail "fechar com pendência: $(windows) janelas / $(config)"
fi
# Fechar durante o Aplicar: o trabalho vai até o fim, e abrir de novo faz uma janela
APP_PATH=/tmp/fake-apps:$PATH app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
touch /tmp/slow-reload
rm -f /tmp/reloads
pointer move $((wx + 594)) $((wy + 1113)) sleep 100 click sleep 700  # os cantos retos
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 1000
swaymsg '[app_id="org.swaydesktop.Theme"] kill' > /dev/null
sleep 1
if [ "$(windows)" = 0 ] && kill -0 "$pid" 2>/dev/null && [ ! -s /tmp/reloads ]; then
  ok "fechar durante o Aplicar tira a janela e o processo segue trabalhando"
else
  fail "fechar durante o Aplicar: $(windows) janelas, processo $(kill -0 "$pid" 2>/dev/null && echo vivo || echo morto)"
fi
APP_PATH=/tmp/fake-apps:$PATH app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
[ "$(windows)" = 1 ] && ok "abrir de novo durante o Aplicar mostra uma janela" || fail "abrir de novo durante o Aplicar: $(windows) janelas"
for _ in $(seq $ticks); do [ -s /tmp/reloads ] && break; sleep 0.1; done
sleep 1
if config | grep -qx 'corners = "square"' && [ "$(cat /tmp/reloads 2>/dev/null | wc -l)" = 1 ]; then
  ok "o Aplicar termina depois da janela fechada"
else
  fail "o Aplicar não terminou: $(config) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
sleep 3
[ "$(windows)" = 1 ] && ok "a janela reaberta continua depois do fim do Aplicar" || fail "a janela reaberta sumiu: $(windows) janelas"
rm -f /tmp/slow-reload
# Com o tema do config não instalado (o Aplicar já abre ativo), mudar só um app de fora não troca o tema. E um config.toml salvo pela metade,
# com a janela aberta, não descarta a escolha que esperava
kill "$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")" 2>/dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
sem_tema='gtk_theme = "Nao-Instalado"\naccent_auto = false\n[enabled.theme_apps]\nkitty = true\nbtop = true\n'
theme adw-gtk3-dark "#2f2f2f" "#dadada" "#3584e4"  # o reserva, para o tema que o Aplicar mandaria existir
printf "$sem_tema" > "$HOME/.config/swaydesk/config.toml"
APP_PATH=/tmp/fake-apps:$PATH app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
pointer move $((wx + 600)) $((wy + 400)) sleep 100 scroll 20 sleep 500
pointer move $((wx + 686)) $((wy + 1138)) sleep 100 click sleep 700  # um dos apps de fora
shot 18-kitty-sem-tema
printf 'x = \n' > "$HOME/.config/swaydesk/config.toml"
sleep 1.5
printf "$sem_tema" > "$HOME/.config/swaydesk/config.toml"
sleep 1.5
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -qE '^(kitty|btop) = false' && break; sleep 0.1; done
sleep 2
if config | grep -qE '^(kitty|btop) = false' && config | grep -qx 'gtk_theme = "Nao-Instalado"'; then
  ok "só um app de fora: o Aplicar não troca o tema, e a escolha sobrevive ao config salvo pela metade"
else
  fail "só um app de fora: $(config)"
fi
rm -rf "$HOME/.themes/adw-gtk3-dark"
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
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
# Cinco passos da roda sobre o campo dos cantos: só marcam, e o Aplicar grava uma vez
pointer move $((wx + 530)) $((wy + 1291)) sleep 100 scroll -5 sleep 1500
if config | grep -qx 'corner_radius = 10  # os cantos' && [ ! -s /tmp/reloads ]; then
  ok "no SwayFX, os efeitos só marcam: sem gravar nem recarregar"
else
  fail "os efeitos mudaram sem o Aplicar: $(config)"
fi
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -q '^corner_radius = 15' && break; sleep 0.1; done
sleep 1
shot 17-efeitos-aplicado
close_info  # a barra empurraria o campo dos cantos
if config | grep -qx 'corner_radius = 15  # os cantos' && config | grep -qx '# os efeitos' \
  && grep -qx 'corner_radius 15' "$HOME/.config/sway/config.d/10-effects.conf" && [ "$(cat /tmp/reloads 2>/dev/null | wc -l)" = 1 ]; then
  ok "no SwayFX, o Aplicar grava os cantos, com o comentário, e recarrega o Sway uma vez só"
else
  fail "os efeitos: $(config) / $(cat "$HOME/.config/sway/config.d/10-effects.conf" 2>&1) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
antes=$(apply_state)
pointer move $((wx + 530)) $((wy + 1291)) sleep 100 click sleep 300
# O wtype segue vivo: quando o teclado virtual some, o campo perde o foco e o valor entra mesmo sem o follow_typing
wtype -s 500 -M ctrl -k a -m ctrl -s 100 '20' -s 3000 &
digitando=$!
sleep 1.5
[ "$(apply_state)" != "$antes" ] && ok "o número digitado já acende o Aplicar, sem Enter nem sair do campo" \
  || fail "o número digitado não acendeu o Aplicar"
wait "$digitando"
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 100
for _ in $(seq $ticks); do config | grep -q '^corner_radius = 20' && break; sleep 0.1; done
sleep 1
shot 17-cantos-digitados
if config | grep -qx 'corner_radius = 20  # os cantos'; then
  ok "o número digitado nos cantos vale no Aplicar sem o Enter"
else
  fail "o número digitado se perdeu: $(config)"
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
# As seções em duas metades: nas linhas da página com dois cartões iguais, a divisão é a mesma em todas
halves() {  # os recortes distintos "x0 x1 x2 x3" das linhas com duas metades iguais, e quantos blocos de linhas
  grim -t ppm /tmp/halves.ppm 2>/dev/null
  python3 - /tmp/halves.ppm <<'PY'
import sys
parts = open(sys.argv[1], "rb").read().split(maxsplit=4)
w, h, pixels = int(parts[1]), int(parts[2]), parts[4]
centers, blocks, last = set(), 0, -100
for y in range(150, h - 80):
    line = pixels[y * w * 3:(y + 1) * w * 3]
    page = line[5 * 3:6 * 3]
    segments, start = [], None
    for x in range(8, w - 6):
        if line[x * 3:x * 3 + 3] != page:
            start = x if start is None else start
        elif start is not None:
            if x - start > 200:
                segments.append((start, x))
            start = None
    if len(segments) != 2:
        continue
    (a, b), (c, d) = segments
    if abs((b - a) - (d - c)) <= 3 and c - b < 30:
        blocks += y > last + 20  # os cantos arredondados picam uma linha de cartões em pedaços
        last = y
        centers.add((b + c) // 2)
print(len(centers), blocks)
PY
}
# Com os apps de fora e os efeitos: todas as seções à vista
kill "$pid" 2>/dev/null
for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
swayfx=1 swayfx_version=0.6
APP_PATH=/tmp/fake-apps:$PATH app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
pointer move $((wx + ww - 23)) $((wy + 300))
for width in 1280 2000 700; do
  swaymsg -q output HEADLESS-1 resolution ${width}x1700
  sleep 2
  shot 22-largura-$width
  read -r splits blocks <<< "$(halves)"
  if [ $width = 700 ]; then
    [ "$splits" = 0 ] && ok "na janela estreita, uma coluna" || fail "estreita com duas metades: $splits divisões, $blocks blocos"
  else
    [ "$splits" = 1 ] && [ "$blocks" -ge 2 ] && ok "em $width px, as seções em metades iguais, com a divisão no mesmo ponto" \
      || fail "em $width px: $splits divisões, $blocks blocos"
  fi
done
swaymsg -q output HEADLESS-1 resolution 1280x1700
restart() {
  kill "$pid" 2>/dev/null
  for _ in $(seq $ticks); do [ "$(windows)" = 0 ] && break; sleep 0.1; done
  app
  for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
  sleep 1.5
  pid=$(pgrep -n -f "swaydesk-theme-app|sway-theme-app")
}
click_apply() { pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 3000; close_info; pointer move $((wx + 600)) $((wy + 400)) sleep 300; }
swayfx=0 swayfx_version=
# Um tema e um componente num Aplicar só: um reload, também num Sway cujo config não lê o 00-accent.conf
printf 'gtk_theme = "Arc-Dark"\n' > "$HOME/.config/swaydesk/config.toml"
restart
pointer move $((wx + 641)) $((wy + 585)) sleep 100 click sleep 500  # o Adwaita
pointer move $((wx + 594)) $((wy + 1091)) sleep 100 click sleep 500  # a mesma opacidade
shot 23-tema-e-componente
rm -f /tmp/reloads
click_apply
if config | grep -qx 'gtk_theme = "Adwaita"' && config | grep -q '^component_opacity' && [ "$(cat /tmp/reloads 2>/dev/null | wc -l)" = 1 ]; then
  ok "um tema e um componente juntos recarregam o Sway uma vez só"
else
  fail "tema e componente: $(config) / reloads: $(cat /tmp/reloads 2>/dev/null | wc -l)"
fi
# Um gerado que não se grava, com um tema junto: a falha é listada e o componente fica marcado
printf 'gtk_theme = "Arc-Dark"\n' > "$HOME/.config/swaydesk/config.toml"
rm -f "$HOME/.config/waybar/accent.css" && mkdir -p "$HOME/.config/waybar/accent.css"
restart
apagado=$(apply_state)
pointer move $((wx + 641)) $((wy + 585)) sleep 100 click sleep 500
pointer move $((wx + 594)) $((wy + 1091)) sleep 100 click sleep 500
pointer move $((wx + ww - 171)) $((wy + 22)) sleep 100 click sleep 3000
shot 24-gerado-falhou
close_info
pointer move $((wx + 600)) $((wy + 400)) sleep 300
[ "$(apply_state)" != "$apagado" ] && ok "com um gerado que não se grava, o componente fica marcado" || fail "o gerado falhou e nada ficou marcado"
rmdir "$HOME/.config/waybar/accent.css"
click_apply
[ "$(apply_state)" = "$apagado" ] && ok "a nova tentativa grava o gerado e limpa" || fail "a nova tentativa não limpou"
# O cursor que falha e a nova tentativa, com um gsettings e um dbus falsos
mkdir -p /tmp/fx-cursor
# Só o set falha: com o list-keys falhando, o app tomaria o esquema por ausente
printf '#!/bin/sh\n[ "$1" = set ] && [ -e /tmp/fail-gsettings ] && exit 1\nexit 0\n' > /tmp/fx-cursor/gsettings
printf '#!/bin/sh\nexit 0\n' > /tmp/fx-cursor/dbus-update-activation-environment
chmod +x /tmp/fx-cursor/*
printf 'gtk_theme = "Arc-Dark"\n' > "$HOME/.config/swaydesk/config.toml"
APP_GSETTINGS=/tmp/fx-cursor/gsettings APP_PATH=/tmp/fx-cursor:$PATH restart
apagado=$(apply_state)
pointer move $((wx + 969)) $((wy + 901)) sleep 100 click sleep 500  # o cursor de 32 px
touch /tmp/fail-gsettings
click_apply
shot 25-cursor-falhou
[ "$(apply_state)" != "$apagado" ] && ok "o cursor que falhou fica marcado" || fail "o cursor falhou e nada ficou marcado"
click_apply
[ "$(apply_state)" != "$apagado" ] && ok "a nova tentativa que falha de novo segue marcada" || fail "a segunda falha perdeu a marca"
rm -f /tmp/fail-gsettings
click_apply
shot 25-cursor-ok
[ "$(apply_state)" = "$apagado" ] && ok "a nova tentativa do cursor que dá certo limpa" || fail "o cursor segue marcado depois de dar certo"
# Em espanhol, na largura padrão do app com os efeitos: as metades continuam, os rótulos quebram
swayfx=1 swayfx_version=0.6
swaymsg -q output HEADLESS-1 resolution 860x2000
APP_LANG=es_ES.UTF-8 APP_PATH=/tmp/fake-apps:$PATH restart
sleep 1
shot 26-es-860
read -r splits blocks <<< "$(halves)"
[ "$splits" = 1 ] && [ "$blocks" -ge 2 ] && ok "em espanhol, a 860 px, duas metades" || fail "es 860: $splits divisões, $blocks blocos"
swaymsg -q output HEADLESS-1 resolution 1280x1700
# As linhas de texto da barra do resumo: a do "Será aplicado" e, com uma escolha esperando, a do motivo
summary_lines() {
  sleep 0.5
  grim -g "$((wx + 15)),$((wy + wh - 56)) 600x54" -t ppm /tmp/barra.ppm
  python3 - <<'PY'
data = open('/tmp/barra.ppm', 'rb').read().split(b'\n', 3)
width, height = map(int, data[1].split())
pixels = data[3]
background = pixels[(height - 1) * width * 3]
rows = [any(abs(pixels[(y * width + x) * 3] - background) > 80 for x in range(width)) for y in range(height)]
print(sum(1 for y, on in enumerate(rows) if on and (y == 0 or not rows[y - 1])))
PY
}
# Em uso, um Adwaita escuro sem a pasta e sem tema instalado: a cor espera um estilo que exista
cat > /tmp/fx-cursor/gsettings <<'EOF'
#!/bin/sh
case "$*" in
  "get "*gtk-theme) echo "'Adwaita'" ;;
  "get "*color-scheme) echo "'prefer-dark'" ;;
  "get "*) exit 1 ;;
esac
EOF
# Guardados, e devolvidos no fim do caso: os casos seguintes contam com eles
mv "$HOME/.themes" /tmp/temas.guardados && mkdir "$HOME/.themes"
printf '# vazio\n' > "$HOME/.config/swaydesk/config.toml"
swayfx=0 swayfx_version=
APP_GSETTINGS=/tmp/fx-cursor/gsettings APP_PATH=/tmp/fx-cursor:$PATH restart
apagado=$(apply_state)
pointer move $((wx + 353)) $((wy + 802)) sleep 100 click sleep 500  # o azul
pointer move $((wx + 600)) $((wy + 400)) sleep 300
shot 27-cor-sem-estilo
[ "$(apply_state)" = "$apagado" ] && ok "só a cor, sem estilo que exista: o Aplicar fica apagado" || fail "a cor sem estilo acendeu o Aplicar"
[ "$(summary_lines)" = 2 ] && ok "o motivo está na tela, embaixo do resumo" || fail "sem o motivo na tela: $(summary_lines) linha(s)"
pointer move $((wx + 594)) $((wy + 1136)) sleep 100 click sleep 500  # os cantos retos
click_apply
shot 27-componente-aplicado
if config | grep -qx 'corners = "square"' && ! config | grep -q '^gtk_theme\|^accent'; then
  ok "com a cor esperando, o Aplicar grava só o componente"
else
  fail "cor e componente sem estilo: $(config)"
fi
pointer move $((wx + 983)) $((wy + 122)) sleep 100 click sleep 700  # o Claro
click_apply
shot 27-claro-aplicado
if config | grep -qx 'gtk_theme = "Adwaita"' && config | grep -qx 'accent = "#3584e4"'; then
  ok "a cor continuou escolhida e vai com o Claro"
else
  fail "a cor se perdeu: $(config)"
fi
[ "$(summary_lines)" = 1 ] && ok "aplicada a escolha, o motivo sai da tela" || fail "o motivo ficou: $(summary_lines) linha(s)"
# O mesmo com uma cor própria salva: nada promete o tema que não existe, e o componente vai
printf 'gtk_theme = "Adwaita-dark"\naccent = "#7a3b8f"\naccent_auto = false\n' > "$HOME/.config/swaydesk/config.toml"
APP_GSETTINGS=/tmp/fx-cursor/gsettings APP_PATH=/tmp/fx-cursor:$PATH restart
apagado=$(apply_state)
shot 28-cor-propria-sem-estilo
[ "$(summary_lines)" = 1 ] && ok "sem nada escolhido, só o resumo" || fail "motivo sem escolha: $(summary_lines) linha(s)"
pointer move $((wx + 594)) $((wy + 1216)) sleep 100 click sleep 500  # os cantos retos, abaixo da paleta aberta
[ "$(apply_state)" != "$apagado" ] && ok "com o componente marcado, o Aplicar acende" || fail "o componente não acendeu o Aplicar"
click_apply
shot 28-cor-propria-aplicado
if config | grep -qx 'corners = "square"' && config | grep -qx 'gtk_theme = "Adwaita-dark"' && [ "$(apply_state)" = "$apagado" ]; then
  ok "com a cor própria salva, o componente vai e o tema que falta não é pedido"
else
  fail "cor própria sem estilo: $(config)"
fi
rm -rf "$HOME/.themes" && mv /tmp/temas.guardados "$HOME/.themes"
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
