#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa o popup da central de notificações num Sway headless: a captura (grim) e os cliques, com o
# ponteiro virtual (swaydesk-vpointer). Roda dentro do contêiner swaydesk-smoke:debian13, como o
# headless-toasts.sh (o mesmo docker run, com os binários swaydesk-notifd, swaydesk-notifications-popup e
# swaydesk-vpointer em /bin).
#
# Para cada versão do popup (rust e python), com o daemon em Rust: três notificações de dois apps, a
# captura, e os cliques no "Limpar" de um grupo, no X de uma linha e no "Sempre" do não perturbe,
# conferidos pelo List do daemon, e o popup segue aberto. Depois, uma crítica com a central aberta: ela fica
# à esquerda da central, e o X dela a dispensa sem fechar a central. Só no Rust: as 5 mais novas de cada app e
# o "Show N more" que mostra as outras, e o grupo segue aberto depois de uma mudança. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-hover.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
. /repo/rust/scripts/lib-dark-text.sh
fake_adw_gtk3_dark  # o tema da sessão como no Debian 13: o adw-gtk3-dark do GTK 4.18
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address=1)
export DBUS_SESSION_BUS_ADDRESS
notify() { python3 /repo/rust/scripts/notify.py "$@"; }
failed=0
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
trap 'kill $keeper 2>/dev/null' EXIT
sleep 0.5
SWAY_NOTIFD_IMPL=rust "$HOME/.local/bin/sway-notifd" 2>/tmp/notifd.err &
for _ in $(seq $ticks); do notify list >/dev/null 2>&1 && break; sleep 0.1; done

expect() {
  if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$3" "$2"; failed=1; fi
}
click() { /bin/swaydesk-vpointer --size 1280x720 move "$1" "$2" click sleep 200; sleep 0.8; }
open_popup() {
  SWAY_NOTIFICATIONS_POPUP_IMPL=$1 "$HOME/.local/bin/waybar-notifications-popup" 2>>/tmp/popup.err & popup=$!
  for _ in $(seq $ticks); do [ -e "$XDG_RUNTIME_DIR/waybar-notifications-popup.pid" ] && break; sleep 0.1; done
  sleep 1.2
}
close_popup() { kill "$popup" 2>/dev/null; wait "$popup" 2>/dev/null; sleep 0.5; }

for impl in rust python; do
  c1=$(notify notify "Mensagem nova" "Oi, tudo bem?" --app Chat --actions "default,Abrir,reply,Responder")
  n1=$(notify notify "Download concluído" "arquivo.iso" --app Navegador)
  c2=$(notify notify "Outra mensagem" "<b>Importante</b>: reunião às 15h" --app Chat)
  open_popup "$impl"
  grim "/out/popup-$impl.png"
  no_light_text "$impl: os cartões (título, corpo e ícone)"
  echo "$impl: popup $(readlink /proc/$popup/exe)"
  click 1237 54  # o "Limpar" do grupo Chat
  expect "$impl: Limpar do grupo tira só o grupo" "$n1" "$(notify list)"
  click 1215 520  # o "Sempre" do não perturbe
  expect "$impl: o não perturbe muda pelo popup" "on" "$(notify dnd)"
  grim "/out/popup-$impl-after.png"
  click 1232 89  # o X da linha que sobrou (só aparece sob o ponteiro, mas o clique vale)
  expect "$impl: o X da linha dispensa" "" "$(notify list)"
  expect "$impl: o popup continua aberto depois dos cliques" "aberto" "$(kill -0 "$popup" 2>/dev/null && echo aberto || echo fechado)"
  close_popup
  notify clear; notify set-dnd off
  # Uma crítica fica na tela com a central aberta, à esquerda dela (a central ocupa o canto dos toasts).
  # O X dela fica a ~32 px da borda direita do toast: 1280 - 6 - (380 + 8) - 32
  crit=$(notify notify "Bateria fraca" "Restam 5%" --app Energia --critical)
  open_popup "$impl"
  grim "/out/popup-$impl-critical.png"
  click 854 26
  expect "$impl: o X da crítica ao lado da central a dispensa" "" "$(notify list)"
  expect "$impl: a central continua aberta depois do clique no toast" "aberto" "$(kill -0 "$popup" 2>/dev/null && echo aberto || echo fechado)"
  close_popup
  notify clear
done
# Só o Rust (o popup em Python está congelado): as 5 mais novas de cada app e o "Show 2 more" para o resto.
# Linhas sem corpo, para caberem sem rolar: o botão fica logo abaixo da quinta do Chat
notify set-dnd on >/dev/null
for i in 1 2 3 4 5 6 7; do eval "chat$i=\$(notify notify 'Chat $i' '' --app Chat)"; done
mail=$(notify notify "Outra" "" --app Correio)
open_popup rust
grim "/out/popup-more.png"
click 1229 437  # onde ficaria o X da "Chat 2": fechado, ali não há linha
expect "rust: o grupo mostra só as 5 mais novas" "$mail $chat7 $chat6 $chat5 $chat4 $chat3 $chat2 $chat1" "$(notify list)"
click 952 436  # o "Show 2 more"
grim "/out/popup-more-open.png"
click 1229 437  # agora o X da "Chat 2"
expect "rust: o Show 2 more mostra as outras" "$mail $chat7 $chat6 $chat5 $chat4 $chat3 $chat1" "$(notify list)"
click 1229 437  # o grupo continua aberto depois do Changed: a "Chat 1" sobe para o lugar dela
expect "rust: o grupo segue aberto depois de uma mudança" "$mail $chat7 $chat6 $chat5 $chat4 $chat3" "$(notify list)"
close_popup
notify clear
# O X de uma linha é um quadrado de 32 px ou mais, e um clique junto ao canto dele já dispensa (só o Rust). O
# ponteiro "fora" fica na própria linha, para a diferença ser só o fundo do botão
notify notify "Download concluído" "arquivo.iso" --app Navegador >/dev/null
open_popup rust
read -r x y w h < <(hover_box 1050 100 1232 89)
grim "/out/popup-close-hover.png"
echo "o X da linha: ${w}x${h} em $x,$y"
expect "rust: o X da linha é quadrado, de 32 px ou mais" "sim" "$([ "$w" = "$h" ] && [ "$w" -ge 32 ] && echo sim || echo "${w}x${h}")"
click $((x + w - 3)) $((y + 2))
expect "rust: um clique junto ao canto do X dispensa" "" "$(notify list)"
close_popup
exit "$failed"
