#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade ou uma dock esquecida confunde a sua sessão.
# O contraste do texto e dos ícones de todos os popups, da barra, da dock, da gaveta, do indicador, do Alt+Tab, do
# menu de sessão, da captura, dos menus e dos avisos, no Claro, no Misto e no Escuro, com o Adwaita, o adw-gtk3 e um
# tema GTK clássico (como o Mint-Y: a cor do texto em toda regra, e sem escuro dentro do tema claro). Cada tela é
# capturada duas vezes, a segunda com o texto transparente, e o contrast.py mede cada letra contra o fundo dela.
# No swaydesk-smoke:debian13-gsettings (o run-all-tests.sh monta só os binários que o script cita, um a um):
#   docker run --rm --init -v <repo>:/repo:ro -v <out>:/out -v <bin>/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     e um -v <bin>/NOME:/bin/NOME:ro para cada um de: swaydesk-audio-popup swaydesk-battery-popup
#     swaydesk-bluetooth-popup swaydesk-brightness-popup swaydesk-caffeine-popup swaydesk-calendar
#     swaydesk-clipboard-popup swaydesk-media-popup swaydesk-network-popup swaydesk-notifd swaydesk-notifications-popup
#     swaydesk-system-popup swaydesk-weather-popup swaydesk-topbar swaydesk-dock swaydesk-drawer swaydesk-tray
#     swaydesk-session-menu swaydesk-capture swaydesk-osd-bar swaydesk-switcher;
#     swaydesk-smoke:debian13-gsettings /repo/rust/scripts/headless-contrast.sh
# SURFACES, MODES e THEMES limitam a rodada. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" "$HOME/.config/gtk-4.0" "$HOME/.config/sway-dock" \
  "$HOME/.local/share/applications" "$HOME/.local/share/sway-dock" /tmp/fakebin /tmp/hist /tmp/backlight/panel
mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do [ -f "$f" ] && cp "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
here=/repo/rust/scripts

# Os temas, cada um claro e escuro. O gtk-3.0 dá o fundo pelo qual a config sabe se o tema é claro
. /repo/rust/scripts/lib-theme.sh
# Como o adw-gtk3 6.5: o mesmo CSS nas duas variantes, e o escuro só dentro do @media
for name in adw-gtk3 adw-gtk3-dark; do
  [ $name = adw-gtk3 ] && theme_dir $name '#fafafb' || theme_dir $name '#222226'
  cat > "$HOME/.themes/$name/gtk-4.0/gtk.css" <<'CSS'
* { color: #2f2f32; }
window, .background { background-color: #fafafb; }
@media (prefers-color-scheme: dark) {
  * { color: #ffffff; }
  window, .background { background-color: #222226; }
}
CSS
  cp "$HOME/.themes/$name/gtk-4.0/gtk.css" "$HOME/.themes/$name/gtk-4.0/gtk-dark.css"
done
classic Classic '#f0f0f0' '#3b3b3b' '#ffd9b0' '#a0a0a0'
classic Classic-Dark '#2e2e33' '#dadada' '#7a4a10' '#77777a'

# Os dados de cada superfície
printf 'texto comum para copiar' > /tmp/hist/4; printf 'outro texto do historico' > /tmp/hist/3
printf '%%PDF-1.7 ' > /tmp/hist/1
cat > /tmp/fakebin/cliphist <<'SCRIPT'
#!/bin/bash
case $1 in
  list) for f in $(ls /tmp/hist | sort -rn); do printf '%s\t' "$f"; cat "/tmp/hist/$f"; printf '\n'; done ;;
  decode) IFS=$'\t' read -r id _; cat "/tmp/hist/$id" ;;
esac
SCRIPT
printf '#!/bin/sh\ncat >/dev/null\n' > /tmp/fakebin/wl-copy
printf '#!/bin/sh\ncase $1 in get-volume) echo "Volume: 0.40" ;; esac\n' > /tmp/fakebin/wpctl
printf '#!/bin/sh\n[ "$1" = subscribe ] && exec sleep 600\n' > /tmp/fakebin/pactl
cat > /tmp/fakebin/upower <<'SCRIPT'
#!/bin/sh
case $1 in
  -e) echo /org/freedesktop/UPower/devices/battery_BAT0 ;;
  -i) printf '  model: 5B10W13930\n    state: discharging\n    energy: 38 Wh\n    energy-full: 49 Wh\n    time to empty: 5.1 hours\n    percentage: 77%%\n' ;;
esac
SCRIPT
# Sem o gammastep os botões da luz noturna ficam desligados e os horários escondidos
printf '#!/bin/sh\nexec sleep 600\n' > /tmp/fakebin/gammastep
chmod +x /tmp/fakebin/*
export PATH=/tmp/fakebin:$PATH BACKLIGHT_DIR=/tmp/backlight
echo 700 > /tmp/backlight/panel/brightness; echo 1000 > /tmp/backlight/panel/max_brightness
python3 - <<'PY'
import json, datetime
today = datetime.date.today()
hours = [{"time": str(h * 300), "chanceofrain": "20", "weatherCode": "116", "tempC": "25",
          "weatherDesc": [{"value": "Partly cloudy"}]} for h in range(8)]
json.dump({"current_condition": [{"weatherCode": "116", "temp_C": "27", "FeelsLikeC": "29", "humidity": "70",
             "windspeedKmph": "18", "winddir16Point": "ESE", "weatherDesc": [{"value": "Partly cloudy"}]}],
           "weather": [{"date": (today + datetime.timedelta(days=i)).isoformat(), "mintempC": "22", "maxtempC": "30",
                        "hourly": hours} for i in range(3)]}, open("/tmp/xdg/waybar-weather.json", "w"))
PY
for i in 1 2 3 4 5 6; do
  printf '[Desktop Entry]\nType=Application\nName=Aplicativo numero %s\nComment=Um aplicativo\nExec=true\nIcon=utilities-terminal\n' $i \
    > "$HOME/.local/share/applications/app$i.desktop"
done
echo app1 > "$HOME/.local/share/sway-dock/pinned"

export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 GSK_RENDERER=cairo
# Sem a barra de título das janelas do Alt+Tab: se ela muda entre as duas capturas, as letras dela entram na conta
printf 'output HEADLESS-1 resolution 1280x720 bg #000000 solid_color\ndefault_border none\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
system_bus=$(dbus-daemon --session --fork --print-address=1)
export DBUS_SYSTEM_BUS_ADDRESS=$system_bus
python3 $here/fake-nm.py > /tmp/nm.log 2>&1 &
# O popup de Bluetooth lê o BlueZ no barramento do sistema
DBUS_SESSION_BUS_ADDRESS=$system_bus python3 $here/fake-bluez.py > /tmp/bluez.log 2>&1 &
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
wtype -s 3600000 -k F24 & keyboard=$!
trap 'kill $keeper $keyboard 2>/dev/null' EXIT
sleep 1

notify() { python3 $here/notify.py "$@"; }
pointer() { /bin/swaydesk-vpointer --size 1280x720 "$@"; }
pids=()
run() { "$@" >> /tmp/surfaces.log 2>&1 & pids+=($!); }
close_all() {
  [ ${#pids[@]} -gt 0 ] && kill "${pids[@]}" 2>/dev/null
  for p in "${pids[@]}"; do wait "$p" 2>/dev/null; done
  pids=()
  pointer move 300 500 sleep 50
  [ -n "$keyboard" ] || { wtype -s 3600000 -k F24 & keyboard=$!; }
}
popup() { run "$HOME/.local/bin/swaydesk-$1-popup"; }
tray_item() { run python3 $here/fake-tray.py watcher; sleep 0.5; run swaydesk-tray; sleep 0.5; run python3 $here/fake-tray.py path; }

open_audio() { popup audio; }
open_battery() { popup battery; }
open_bluetooth() { popup bluetooth; }
open_brightness() { popup brightness; }
open_caffeine() { popup caffeine; }
open_calendar() { run "$HOME/.local/bin/swaydesk-calendar"; }
open_clipboard() { popup clipboard; }
open_clipboard_selected() { popup clipboard; sleep 2; wtype -s 200 texto; wtype -s 200 -M ctrl -k a -m ctrl; }
open_media() {
  rm -f /tmp/mpris.in; mkfifo /tmp/mpris.in
  run sh -c "exec /repo/tests/fakes/mpris-player '$DBUS_SESSION_BUS_ADDRESS' um 'Player de teste' </tmp/mpris.in"
  exec 8>/tmp/mpris.in
  echo '{"status": "Playing", "meta": {"xesam:title": "Cancao de Teste", "xesam:artist": ["Artista"], "xesam:album": "Disco", "mpris:length": 200000000, "mpris:trackid": "/faixa/1"}, "props": {"Position": 0}}' >&8
  sleep 1; popup media
}
open_network() { popup network; }
open_history() {
  run "$HOME/.local/bin/swaydesk-notifd"
  wait_for notify list
  notify set-dnd on
  notify notify "Mensagem nova" "Oi, tudo bem?" --app Chat --actions "default,Abrir,reply,Responder" > /dev/null
  notify notify "Download concluido" "arquivo.iso" --app Navegador > /dev/null
  popup notifications
}
open_system() { popup system; }
open_weather() { popup weather; }
open_toasts() {
  run "$HOME/.local/bin/swaydesk-notifd"
  wait_for notify list
  notify set-dnd off
  notify notify "Mensagem nova" "Oi, tudo bem?" --app Chat --actions "default,Abrir,reply,Responder" --timeout 60000 > /dev/null
  notify notify "Bateria fraca" "Restam 5%" --app Energia --critical > /dev/null
}
open_topbar() { run swaydesk-topbar; }
open_dock() { run swaydesk-dock; }
open_dock_menu() { run swaydesk-dock; sleep 2; pointer move 612 688 sleep 300 click right sleep 500 move 612 640 sleep 100; }
open_drawer() {
  run "$HOME/.local/bin/swaydesk-drawer" start; sleep 1.5
  "$HOME/.local/bin/swaydesk-drawer" >> /tmp/surfaces.log 2>&1
}
open_tray_menu() { tray_item; sleep 1.5; pointer move 1262 13 click right sleep 500; }
open_session_menu() { run "$HOME/.local/bin/swaydesk-session-menu"; }
open_capture() { run "$HOME/.local/bin/swaydesk-capture" shot; }
open_osd() {
  run "$HOME/.local/bin/swaydesk-osd-bar"
  wait_for test -s "$XDG_RUNTIME_DIR/sway-osd-bar.pid"
  # O indicador some em pouco mais de 1 s: o sinal se repete enquanto a tela é capturada
  echo "volume 40" > "$XDG_RUNTIME_DIR/sway-osd-bar.state"
  run sh -c "while kill -USR1 ${pids[-1]} 2>/dev/null; do sleep 0.3; done"
}
window() {
  run python3 -c '
import gi, sys
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
w = Gtk.Window(title=sys.argv[1]); w.show_all(); Gtk.main()' "$1"
}
open_switcher() {
  # Sem o teclado que fica: com um teclado sem o Alt apertado, o cartão fecha na hora
  kill $keyboard; wait $keyboard 2>/dev/null; keyboard=
  window "Janela um"; window "Janela dois"; sleep 1.5
  SWAY_SWITCHER_SHOW_MS=50 SWAY_SWITCHER_FOCUS_MS=60000 run "$HOME/.local/bin/swaydesk-switcher" daemon
  wait_for test -s "$XDG_RUNTIME_DIR/sway-switcher.pid"; sleep 0.5
  "$HOME/.local/bin/swaydesk-switcher" next
}

surfaces=${SURFACES:-audio battery bluetooth brightness caffeine calendar clipboard clipboard_selected media network
  history system weather toasts topbar dock dock_menu drawer tray_menu session_menu capture osd switcher}
failed=0
# A referência de cada superfície é o Adwaita do mesmo modo (roda primeiro): o outro tema não pode ter mais letras
# abaixo de 2:1, nem a pior abaixo de 85% da dela (ou de 3:1), nem perder letras (um texto da cor do fundo some das
# duas capturas)
declare -A base_groups base_worst base_below
# No Escuro, um tema de terceiros escuro fica como antes, com as cores dele por cima das nossas (um `*` chega a pôr o
# texto dele sobre o destaque): ali o piso é só o texto não sumir no fundo
verdict() {  # modo tema superfície grupos pior abaixo2
  local key=$3 kde=
  [ "$1" != misto_kde ] || kde=1
  if [ "$1" = escuro ] && [ "$2" = classic ]; then
    awk -v g="$4" -v w="$5" -v bg="${base_groups[$key]:-$4}" 'BEGIN { exit !(g > 0 && g >= bg * 0.8 && w >= 1.5) }'
    return
  fi
  shift
  if [ "$1" = adwaita ] && [ -z "$kde" ]; then base_groups[$key]=$3 base_worst[$key]=$4 base_below[$key]=$5; fi
  # O Adwaita é a referência, mas não qualquer uma: nem o secundário apagado fica abaixo de 1,5:1
  if [ "$1" = adwaita ] && ! awk -v w="$4" 'BEGIN { exit !(w >= 1.5) }'; then return 1; fi
  local most=3; [ "$key" != system ] || most=2
  awk -v g="$3" -v w="$4" -v b="$5" -v bg="${base_groups[$key]:-$3}" -v bw="${base_worst[$key]:-3}" \
    -v bb="${base_below[$key]:-0}" -v most=$most 'BEGIN { floor = bw * 0.85; if (floor > most) floor = most
      exit !(g > 0 && g >= bg * 0.8 && w >= floor && b <= bb) }'
}
# A tela parada: duas capturas iguais, e diferente da tela vazia
settle() {  # arquivo, vazia
  local i
  sleep 1
  for i in $(seq 40); do
    grim -t ppm /tmp/a.ppm; sleep 0.4; grim -t ppm "$1"
    cmp -s /tmp/a.ppm "$1" && ! cmp -s "$1" "$2" && return 0
  done
}
# capture SUPERFICIE ARQUIVO
capture() {
  rm -rf "$XDG_RUNTIME_DIR"/*.pid "$XDG_RUNTIME_DIR"/*.lock "$HOME/.local/state" "$HOME/.local/share/waybar-clipboard"
  grim -t ppm /tmp/empty.ppm
  "open_$1"
  settle "$2" /tmp/empty.ppm
  cmp -s "$2" /tmp/empty.ppm && cp /tmp/empty.ppm "$2"
}
printf 'mode\ttheme\tsurface\tgroups\tlow\tworst\tbelow2\tat\n' > /out/contrast.tsv
# misto_kde: o Misto com o prefer-dark já no settings.ini, como o KDE o deixa; o GTK 4.24 não escurece só com isso
for mode in ${MODES:-claro misto misto_kde escuro}; do
  # O misto_kde é comparado com o Misto, que roda antes dele
  [ $mode = misto_kde ] || base_groups=() base_worst=() base_below=()
  for theme in ${THEMES:-adwaita adw classic}; do
    case $theme in
      adwaita) light=Adwaita dark=Adwaita-dark ;;
      adw) light=adw-gtk3 dark=adw-gtk3-dark ;;
      classic) light=Classic dark=Classic-Dark ;;
    esac
    name=$light prefer=0 components=false
    case $mode in claro) components=true ;; escuro) name=$dark prefer=1 ;; misto_kde) prefer=1 ;; esac
    printf 'gtk_theme = "%s"\nlight_components = %s\nweather_location = "Teste"\n' "$name" $components \
      > "$HOME/.config/swaydesk/config.toml"
    printf '[Settings]\ngtk-theme-name=%s\ngtk-application-prefer-dark-theme=%s\n' "$name" $prefer \
      > "$HOME/.config/gtk-4.0/settings.ini"
    # Onde há o gsettings, ele vale mais que o settings.ini; o color-scheme vai como o app Tema o grava
    if command -v gsettings >/dev/null; then
      export GSETTINGS_BACKEND=keyfile
      scheme=prefer-light; [ $mode = escuro ] && scheme=prefer-dark
      gsettings set org.gnome.desktop.interface gtk-theme "$name"
      gsettings set org.gnome.desktop.interface color-scheme $scheme
    fi
    shown=$surfaces; [ $mode != misto_kde ] || shown=${SURFACES:-clipboard history}
    for surface in $shown; do
      shot=/out/$mode-$theme-$surface
      rm -f "$HOME/.config/gtk-4.0/gtk.css"
      capture "$surface" /tmp/normal.ppm; grim "$shot.png"
      # O texto de exemplo da busca, depois do cursor: tem de ser igual no Misto e no Escuro
      [ "$surface" != clipboard ] || grim -g "961,28 99x16" -t ppm /tmp/field-$mode-$theme.ppm
      close_all; sleep 0.3
      printf '* { color: transparent; caret-color: transparent; text-shadow: none; }\n' > "$HOME/.config/gtk-4.0/gtk.css"
      capture "$surface" /tmp/blank.ppm; close_all; sleep 0.3
      read -r groups low worst below at < <(python3 $here/contrast.py /tmp/normal.ppm /tmp/blank.ppm)
      printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' $mode $theme "$surface" "$groups" "$low" "$worst" "$below" "$at" >> /out/contrast.tsv
      line="$mode $theme $surface: $groups grupos, 2% $low, pior $worst, $below abaixo de 2 (em $at)"
      # No popup do sistema os dados mudam entre as duas capturas (barras, processos, botões), e o pedaço que mudou
      # conta como letra: vale o 2º percentil, não a pior, com o piso de 2:1
      judged=$worst under=$below; [ "$surface" != system ] || { judged=$low under=0; }
      if verdict $mode $theme "$surface" "$groups" "$judged" "$under"; then echo "ok      $line"
      else echo "FALHOU  $line"; failed=1; fi
    done
  done
done
# Só com o tema de terceiros: com o Adwaita e o adw-gtk3 da sessão, o Misto (Adwaita com prefer-dark) e o Escuro
# (Adwaita-dark pelo nome) já tinham fundos um pouco diferentes
for theme in ${THEMES:-classic}; do
  [ $theme = classic ] || continue
  [ -f /tmp/field-misto-$theme.ppm ] && [ -f /tmp/field-escuro-$theme.ppm ] || continue
  if cmp -s /tmp/field-misto-$theme.ppm /tmp/field-escuro-$theme.ppm; then echo "ok      $theme: o texto de exemplo da busca igual no Misto e no Escuro"
  else echo "FALHOU  $theme: o texto de exemplo da busca difere entre o Misto e o Escuro"; failed=1; fi
done
exit $failed
