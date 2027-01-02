#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar (o host vê os processos dele).
# O Super com a grade de apps de verdade: ela anota a hora em que fez o pedido do toque quando acaba de aparecer ou de sair, um Super+clique no fundo
# dela logo depois de um toque só a fecha, e ao sair devolve o teclado antes de refazer a lista de apps, que demora. O sway-super é
# o de verdade. Nunca com o UID de quem usa o host: o sway-super dele esperaria pelos press daqui. Roda dentro do contêiner
# swaydesk-smoke:debian13, com o repositório em /repo e os binários em /bin:
#
#   docker run --rm --init --memory 2g --memory-swap 2g -u 64000:64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-drawer:/bin/swaydesk-drawer:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     swaydesk-smoke:debian13 timeout 200 /repo/rust/scripts/headless-drawer-super.sh
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg LANG=C.UTF-8 GDK_BACKEND=wayland GTK_A11Y=none
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" "$HOME/.local/share/applications" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for tool in jq wtype swaydesk-vpointer swaydesk-drawer; do command -v $tool >/dev/null || { echo "FALHOU  falta o $tool na imagem"; exit 1; }; done
cp /repo/home/.local/bin/sway-super "$HOME/.local/bin/"
printf '#!/bin/bash\nexec -a sway-drawer /bin/swaydesk-drawer "$@"\n' > "$HOME/.local/bin/sway-drawer"; chmod +x "$HOME/.local/bin/"*
app() { printf '[Desktop Entry]\nType=Application\nName=App %s\nExec=true\nIcon=utilities-terminal\n' "$1" > "$HOME/.local/share/applications/app$1.desktop"; }
for i in $(seq 1500); do app "$i"; done  # muitos: refazer a lista leva centenas de ms, e o que se mede é não esperar por ela
{ echo 'output * resolution 1280x720 position 0 0'; echo 'set $mod Mod4'; echo 'set $bin ~/.local/bin'; echo 'default_border none'
  grep -hE '^(bindsym|exec_always) .*sway-super|^floating_modifier' /repo/home/.config/sway/keys/base.conf; } > /tmp/config
sway -c /tmp/config > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1; SWAYSOCK=$(ls "$XDG_RUNTIME_DIR"/sway-ipc.*.sock); export SWAYSOCK
wtype -s 3600000 -k F24 & keyboard=$!  # o seat precisa de um teclado e de um ponteiro o tempo todo
/bin/swaydesk-vpointer sleep 3600000 & mouse=$!
trap 'kill $keyboard $mouse $(cat "$XDG_RUNTIME_DIR/sway-drawer.pid" 2>/dev/null) 2>/dev/null; swaymsg -q exit' EXIT
failed=0
check() { if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: %s (esperado: %s)\n' "$1" "$2" "$3"; failed=1; fi; }
shown() { [ -e "$XDG_RUNTIME_DIR/sway-drawer.shown" ]; }
hidden() { ! shown; }
focused() { swaymsg -t get_tree | jq -e 'any(recurse(.nodes[]?, .floating_nodes[]?); .focused)' >/dev/null; }
taken() { shown && ! focused; }
given() { hidden && focused; }
grid() { if taken; then echo aberta; elif given; then echo fechada; else echo a meio; fi; }
asked() { python3 -c 'import sys
at, what = open(sys.argv[1]).read().split()
try: met = open(sys.argv[1] + ".met").read().split()[0] == at
except OSError: met = False
print(what, "feito" if met else "por fazer")' "$XDG_RUNTIME_DIR/sway-super.state.asked"; }
tap() { wtype -P Super_L -M logo -s 60 -m logo -p Super_L; }
"$HOME/.local/bin/sway-drawer" start > /tmp/drawer.log 2>&1 &
up() { [ -s "$XDG_RUNTIME_DIR/sway-drawer.pid" ]; }
wait_for up; sleep 3

tap; wait_for taken; sleep 0.5
check "um toque abre a grade" "$(grid)" aberta; check "aberta, o pedido está feito" "$(asked)" "open feito"
tap; wait_for given; sleep 0.5
check "outro toque fecha-a" "$(grid)" fechada; check "fechada, o pedido está feito" "$(asked)" "close feito"

# Abrir, fechar com o Esc e abrir outra vez, e logo um Super+clique no fundo dela: tudo dentro dos 3 s em que um pedido vale
tap; wait_for taken; wtype -k Escape; wait_for given; tap; wait_for taken; sleep 0.2
wtype -P Super_L -M logo -s 900 -m logo -p Super_L & keys=$!
sleep 0.3; /bin/swaydesk-vpointer move 5 5 sleep 80 click left; wait_for given; wait $keys; sleep 0.8
check "Super+clique no fundo, logo depois de um toque: não abre outra vez" "$(grid)" fechada

# Um app novo com a grade aberta: ao sair ela refaz a lista, e o teclado não espera por isso
# Conta as perguntas ao Sway sem ninguém com o foco, de quando a grade se dá por fechada até o teclado voltar: eram umas 70 (140 ms)
hidden || { wtype -k Escape; wait_for given; sleep 0.5; }  # o caso anterior, se falhou, deixou-a aberta
tap; wait_for taken; app new; sleep 1; tap & toque=$!
for _ in $(seq $((ticks * 100))); do hidden && break; sleep 0.001; done
looks=0; for _ in $(seq $((ticks * 10))); do focused && break; looks=$((looks + 1)); done
wait $toque; echo "nota    sem ninguém com o foco: $looks perguntas"
check "a grade sai com a lista por refazer: o teclado volta logo" "$([ "$looks" -le 10 ] && echo sim)" sim
wait_for given; sleep 1; tap; wait_for taken; check "e abre de novo" "$(grid)" aberta
exit $failed
