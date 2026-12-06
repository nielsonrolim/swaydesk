#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa o [enabled] do config.toml numa sessão Sway headless: o sway-if-enabled nos exec, a grade que confere
# sozinha o app_grid e o sway-waybar com o config filtrado. Roda dentro do contêiner swaydesk-smoke:debian13,
# com o repositório em /repo e os binários swaydesk-dock, swaydesk-drawer e swaydesk-desktop-config em /bins:
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release:/bins:ro swaydesk-smoke:debian13 timeout 240 /repo/rust/scripts/headless-enabled.sh
#
# A imagem não tem a Waybar: uma falsa registra o -c que o sway-waybar passa. Os casos: com dock e app_grid
# desligados, nem a dock nem a grade sobem, e o Super (sway-drawer) não abre nada; a barra sobe com o config
# sem o módulo do tempo; com um modelo quebrado, sobe com o modelo e avisa; ligando de novo e repetindo os
# exec, a dock e a grade sobem. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" "$HOME/.config/waybar" /tmp/fake && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for b in dock drawer desktop-config; do cp "/bins/swaydesk-$b" "$HOME/.local/bin/"; done
cp /repo/home/.config/waybar/config.jsonc "$HOME/.config/waybar/config.jsonc"
cat > /tmp/fake/waybar <<'EOF'
#!/bin/sh
echo "$*" >> /tmp/waybar-args
sleep 3600
EOF
chmod +x /tmp/fake/waybar
export PATH=/tmp/fake:$PATH

config() {  # dock app_grid weather
  printf '[enabled]\ndock = %s\napp_grid = %s\n[enabled.bar]\nweather = %s\n' "$1" "$2" "$3" > "$HOME/.config/swaydesk/config.toml"
}
config false false false

cat > /tmp/sway.conf <<'EOF'
output HEADLESS-1 resolution 1280x720
set $bin ~/.local/bin
exec $bin/sway-if-enabled dock sh -c '$bin/sway-dock'
exec $bin/sway-if-enabled app_grid $bin/sway-drawer start
EOF
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8 GTK_A11Y=none
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)

failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
# Sem os zumbis: o contêiner não tem um init que recolha os órfãos, e o programa que o sway-component stop
# encerrou ficaria contado como no ar
running() { ps -eo stat=,comm= | awk -v name="$1" '$2 == name && $1 !~ /^Z/ { found = 1 } END { exit !found }'; }
wait_running() {  # nome, 1 ou 0
  for _ in $(seq $ticks); do
    if running "$1"; then [ "$2" = 1 ] && return 0; else [ "$2" = 0 ] && return 0; fi
    sleep 0.1
  done
  return 1
}

sleep 4
running sway-dock && fail "a dock subiu desligada" || ok "dock = false: a dock não sobe"
running sway-drawer && fail "a grade subiu desligada" || ok "app_grid = false: a grade não sobe"
grep -q "dock is off in \[enabled\]" /tmp/sway.log && ok "o log diz que a dock está desligada" || fail "sem o aviso no log"
timeout 10 "$HOME/.local/bin/sway-drawer"; rc=$?
sleep 1
[ $rc = 0 ] && ! running sway-drawer && ok "o Super (sway-drawer) não abre a grade desligada" || fail "o sway-drawer abriu ou falhou ($rc)"

# A barra: o config sem o módulo do tempo, a partir do modelo dos dotfiles
"$HOME/.local/bin/sway-waybar" > /tmp/waybar.log 2>&1 & loop=$!
for _ in $(seq $ticks); do [ -s /tmp/waybar-args ] && break; sleep 0.1; done
gen=$HOME/.config/swaydesk/waybar/config.jsonc
if grep -qx -- "-c $gen" /tmp/waybar-args; then ok "a Waybar sobe com o config filtrado"; else fail "a Waybar subiu com: $(cat /tmp/waybar-args)"; fi
python3 - "$gen" <<'PY' && ok "o filtrado não tem o custom/weather e tem o resto" || fail "o filtrado está errado"
import json, re, sys
text = re.sub(r"^//.*$", "", open(sys.argv[1]).read(), flags=re.M)
data = json.loads(text)
mods = data["modules-left"] + data["modules-center"] + data["modules-right"]
assert "custom/weather" not in mods and "custom/clock" in mods and "tray" in mods, mods
PY
pkill -f "sleep 3600"; kill $loop 2>/dev/null; wait $loop 2>/dev/null
: > /tmp/waybar-args

# Um modelo quebrado: a Waybar sobe com ele mesmo (a barra nunca some), e o log avisa
echo '{ quebrado' > "$HOME/.config/waybar/config.jsonc"
"$HOME/.local/bin/sway-waybar" > /tmp/waybar2.log 2>&1 & loop=$!
for _ in $(seq $ticks); do [ -s /tmp/waybar-args ] && break; sleep 0.1; done
grep -qx -- "-c $HOME/.config/waybar/config.jsonc" /tmp/waybar-args && ok "modelo quebrado: sobe com o modelo" || fail "modelo quebrado: $(cat /tmp/waybar-args)"
grep -q "was not generated" /tmp/waybar2.log && ok "e avisa no log" || fail "sem o aviso: $(cat /tmp/waybar2.log)"
pkill -f "sleep 3600"; kill $loop 2>/dev/null; wait $loop 2>/dev/null

# Ligando de novo: os mesmos exec sobem a dock e a grade
config true true true
swaymsg -q 'exec ~/.local/bin/sway-if-enabled dock ~/.local/bin/sway-dock'
swaymsg -q 'exec ~/.local/bin/sway-if-enabled app_grid ~/.local/bin/sway-drawer start'
wait_running sway-dock 1 && ok "dock = true: a dock sobe" || { fail "a dock não subiu"; tail -20 /tmp/sway.log; }
wait_running sway-drawer 1 && ok "app_grid = true: a grade sobe" || fail "a grade não subiu"

# Na hora, pelo sway-component (o laço do config do Sway, que a Central liga e desliga): sem um login novo
# A dock e a grade de antes (sem o laço) saem de vez: um pkill no meio da subida (o lançador em Python antes do
# exec) não as pega, e a que sobra seria a de fora do laço que o run se recusa a dobrar
for _ in $(seq $ticks); do
  pkill -x sway-dock; pkill -x sway-drawer
  if ! running sway-dock && ! running sway-drawer; then
    sleep 1
    ! running sway-dock && ! running sway-drawer && break
  fi
  sleep 0.1
done
swaymsg -q 'exec ~/.local/bin/sway-component run dock'
swaymsg -q 'exec ~/.local/bin/sway-component run app_grid'
wait_running sway-dock 1 && ok "sway-component run: a dock sobe" || fail "o run não subiu a dock"
wait_running sway-drawer 1 && ok "sway-component run: a grade sobe" || fail "o run não subiu a grade"
config false false true
"$HOME/.local/bin/sway-component" stop dock
"$HOME/.local/bin/sway-component" stop app_grid
wait_running sway-dock 0 && ok "desligada na hora, a dock sai" || fail "a dock não saiu"
wait_running sway-drawer 0 && ok "desligada na hora, a grade sai" || fail "a grade não saiu"
sleep 2
running sway-dock && fail "a dock voltou depois do stop" || ok "e a dock não volta"
running sway-drawer && fail "a grade voltou depois do stop" || ok "e a grade não volta"
timeout 10 "$HOME/.local/bin/sway-drawer"; rc=$?
sleep 1
[ $rc = 0 ] && ! running sway-drawer && ok "o Super não abre a grade desligada na hora" || fail "o sway-drawer abriu ou falhou ($rc)"
config true true true
swaymsg -q 'exec ~/.local/bin/sway-component run dock'
wait_running sway-dock 1 && ok "ligada de novo na hora, a dock volta" || fail "a dock não voltou"
exit $failed
