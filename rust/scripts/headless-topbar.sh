#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# Testa a barra superior (swaydesk-topbar) num Sway headless, dentro do contêiner swaydesk-smoke:debian13 (ou da
# swaydesk-smoke:arch, com os binários do Arch):
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-topbar:/bin/swaydesk-topbar:ro \
#     -v <bin>/swaydesk-vpointer:/bin/swaydesk-vpointer:ro swaydesk-smoke:debian13 /repo/rust/scripts/headless-topbar.sh
# Uma barra de 26 px por tela, telas que saem e voltam (também todas), os módulos (com programas falsos no ~/.local/bin:
# um processo só, reaberto quando sai, o clique, e nenhum depois da barra) e o fim com o Sway. Sai com 1 se algo falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
printf 'output * resolution 1280x720\n' > /tmp/sway.conf
export DBUS_SESSION_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address=1)
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
failed=0
# De cada tela ligada, "nome:y da área à vista": 26 é uma barra, 52 seriam duas, 0 nenhuma (o IPC do Sway 1.10 não lista
# as superfícies layer-shell)
bars() {
  python3 -c '
import json, subprocess
def get(what):
    return json.loads(subprocess.check_output(["swaymsg", "-r", "-t", what]))
outputs = {o["name"]: o["rect"]["y"] for o in get("get_outputs") if o["active"]}
top = {w["output"]: w["rect"]["y"] - outputs[w["output"]] for w in get("get_workspaces") if w["visible"]}
print(" ".join("%s:%s" % (name, top.get(name)) for name in sorted(outputs)), end=" ")
'
}
is() { [ "$(bars)" = "$1 " ]; }
expect() {
  wait_for is "$2"
  sleep 0.5
  if is "$2"; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$(bars)" "$2"; failed=1; fi
}
mkdir -p "$HOME/.local/bin"
# O relógio falso sai na primeira vez, para ser reaberto; depois fica. O calendário só anota o clique
cat > "$HOME/.local/bin/waybar-clock" <<'FAKE'
#!/bin/sh
echo '{"text":"00000000000000000000","tooltip":""}'
echo "run ${GSK_RENDERER:-unset}" >> /tmp/clock-runs
[ "$(wc -l < /tmp/clock-runs)" -gt 1 ] || exit 0
echo $$ > /tmp/clock-pid
exec sleep 600
FAKE
printf '#!/bin/sh\necho "click ${GSK_RENDERER:-unset}" >> /tmp/clicks\n' > "$HOME/.local/bin/waybar-calendar"
chmod +x "$HOME/.local/bin/waybar-clock" "$HOME/.local/bin/waybar-calendar"
swaydesk-topbar > /tmp/topbar.log 2>&1 &
bar=$!
expect "uma barra em cada tela, acima das janelas" "HEADLESS-1:26 HEADLESS-2:26"
runs() { [ "$(wc -l < /tmp/clock-runs 2>/dev/null)" = "$1" ]; }
wait_for runs 2
sleep 1
if runs 2; then echo "ok      um programa por módulo, com duas telas, e reaberto quando sai"; else echo "FALHOU  o relógio rodou $(wc -l < /tmp/clock-runs) vezes"; failed=1; fi
# O ponteiro fica: sem dispositivo, ele some com o programa que o cria
swaydesk-vpointer --size 2560x720 move 640 13 click sleep 600000 &
pointer=$!
if wait_for test -s /tmp/clicks; then echo "ok      o clique no módulo"; else echo "FALHOU  o clique no relógio não chegou"; failed=1; fi
kill $pointer
# O cairo é só da barra: um app aberto por ela não pode desenhar por CPU
if grep -q cairo /tmp/clock-runs /tmp/clicks; then echo "FALHOU  os programas herdaram o GSK_RENDERER da barra"; failed=1; else echo "ok      os programas não herdam o renderizador da barra"; fi
swaymsg -q create_output
expect "a tela que entra ganha a dela" "HEADLESS-1:26 HEADLESS-2:26 HEADLESS-3:26"
swaymsg -q output HEADLESS-3 unplug
expect "a tela que sai leva a dela" "HEADLESS-1:26 HEADLESS-2:26"
for _ in 1 2 3 4 5; do
  swaymsg -q output HEADLESS-2 disable; sleep 0.1; swaymsg -q output HEADLESS-2 enable; sleep 0.1
done
expect "uma tela que pisca" "HEADLESS-1:26 HEADLESS-2:26"
swaymsg -q 'output HEADLESS-1 disable, output HEADLESS-2 disable'
sleep 1
swaymsg -q 'output HEADLESS-1 enable, output HEADLESS-2 enable'
expect "todas as telas saem e voltam" "HEADLESS-1:26 HEADLESS-2:26"
# As janelas das telas que saem são reaproveitadas: destruídas, cada queda deixaria os buffers delas para trás
buffers() { awk '/^Pss_Shmem:/{print $2}' "/proc/$bar/smaps_rollup"; }
drops() {
  for _ in $(seq "$1"); do swaymsg -q 'output HEADLESS-1 disable, output HEADLESS-2 disable'; sleep 0.2; swaymsg -q 'output HEADLESS-1 enable, output HEADLESS-2 enable'; sleep 0.3; done
  sleep 1
}
drops 5; before=$(buffers); drops 40; after=$(buffers)
if [ "$((after - before))" -lt 800 ]; then echo "ok      40 quedas dos monitores não somam memória"; else echo "FALHOU  40 quedas dos monitores somaram $((after - before)) kB de buffers"; failed=1; fi
expect "uma barra por tela depois das quedas" "HEADLESS-1:26 HEADLESS-2:26"
# Um programa que escreve sem parar, e outro que nunca acaba a linha, não travam a barra nem enchem a memória
rss() { awk '/^Rss:/{print $2}' "/proc/$bar/smaps_rollup"; }
cpu() { awk '{print $14 + $15}' "/proc/$bar/stat"; }
flood() {
  printf '#!/bin/sh\nexec %s\n' "$2" > "$HOME/.local/bin/waybar-clock"
  local size spent; size=$(rss)
  kill "$(cat /tmp/clock-pid)" 2>/dev/null
  pkill -u "$(id -u)" -x yes; pkill -u "$(id -u)" -x tr
  wait_for pgrep -u "$(id -u)" -x "$3" > /dev/null
  spent=$(cpu); sleep 3; spent=$(($(cpu) - spent))
  if pgrep -u "$(id -u)" -x "$3" > /dev/null && [ "$spent" -lt 90 ] && [ "$(($(rss) - size))" -lt 20000 ]; then echo "ok      $1 ($spent centésimos de CPU em 3 s)"
  else echo "FALHOU  $1: $spent centésimos de CPU em 3 s, $(($(rss) - size)) kB a mais"; failed=1; fi
}
cp "$HOME/.local/bin/waybar-clock" /tmp/clock-fake
flood "um módulo que escreve sem parar" 'yes "{\"text\":\"a\"}"' yes
flood "um módulo com uma linha sem fim" "tr '\\0' x < /dev/zero" tr
cp /tmp/clock-fake "$HOME/.local/bin/waybar-clock"; rm -f /tmp/clock-pid; pkill -u "$(id -u)" -x tr
wait_for test -s /tmp/clock-pid
# A config que muda os blocos refaz o conteúdo, não a janela: o espaço reservado nunca dobra
mkdir -p "$HOME/.config/swaydesk"
: > /tmp/tops
( while :; do bars >> /tmp/tops; echo >> /tmp/tops; sleep 0.05; done ) &
sampling=$!
sleep 0.3
printf '[enabled.bar]\nclock = false\n' > "$HOME/.config/swaydesk/config.toml"
sleep 2
kill $sampling; wait $sampling 2>/dev/null
# A última linha pode ter sido cortada no kill
sed -i '$d' /tmp/tops
if grep -qv '^HEADLESS-1:26 HEADLESS-2:26 $' /tmp/tops; then echo "FALHOU  a mudança de config moveu as janelas: $(sort -u /tmp/tops)"; failed=1; else echo "ok      a mudança de config não move as janelas"; fi
# A bandeja, no lugar dela: o nome do watcher no barramento, o ícone, e o menu pelo clique
python3 /repo/rust/scripts/fake-tray.py name > /tmp/fake.log 2>&1 &
fake=$!
watcher() { busctl --user status org.kde.StatusNotifierWatcher > /dev/null 2>&1; }
has() { grep -qE "$1" /tmp/topbar.log; }
count() { grep -cE "$1" /tmp/topbar.log; }
ok() { if "${@:2}"; then echo "ok      $1"; else echo "FALHOU  $1"; failed=1; fi; }
ok "a barra serve a bandeja" wait_for watcher
ok "o ícone do programa chega a ela" wait_for has "item loaded"
# A config que redesenha a barra não pode somar controles na janela: o segundo clique no ícone só fecha o menu
printf '[enabled.bar]\nclock = false\nmedia = false\n' > "$HOME/.config/swaydesk/config.toml"; sleep 2
click() { swaydesk-vpointer --size 2560x720 move 1262 13 click right sleep 1500; }
click
ok "o clique no ícone abre o menu" wait_for has "menu open:"
click
opened_once() { [ "$(count 'menu open:')" = 1 ] && has "menu closed"; }
ok "outro clique nele só fecha, mesmo com a barra redesenhada" opened_once
kill $fake
# SIGUSR1 (o Alt+B do perfil dwm) esconde e mostra, soltando o espaço; uma tela ligada com a barra escondida não a mostra
kill -USR1 $bar
expect "SIGUSR1 esconde a barra" "HEADLESS-1:0 HEADLESS-2:0"
swaymsg -q create_output
expect "a tela nova entra com a barra escondida" "HEADLESS-1:0 HEADLESS-2:0 HEADLESS-4:0"
kill -USR1 $bar
expect "outro SIGUSR1 mostra" "HEADLESS-1:26 HEADLESS-2:26 HEADLESS-4:26"
swaymsg -q output HEADLESS-4 unplug
# A janela de uma tela que saiu serve à próxima: do tamanho dela, e desenhada na escala dela. `drawn TELA LARGURA ESCALA`: a
# barra vai de ponta a ponta e acaba nos 26 px, contra o fundo vermelho
drawn() {
  grim -t ppm -o "$1" /tmp/out.ppm 2>/dev/null && python3 -c '
import sys
data = open("/tmp/out.ppm", "rb").read().split(b"\n", 3)
width, height = map(int, data[1].split())
scale = float(sys.argv[2])
# numa escala quebrada o vermelho do swaybg sai escuro
red = lambda x, y: (lambda r, g, b: r > 50 and g == b == 0)(*data[3][(y * width + x) * 3:][:3])
end = round(26 * scale)
sys.exit(not (width == int(sys.argv[1]) and all(not red(x, y) for x in (1, width - 2) for y in (1, end - 2)) and all(red(x, end + 2) for x in (1, width - 2))))
' "$2" "$3"
}
drawn_ok() { if wait_for drawn "$2" "$3" "$4"; then echo "ok      $1"; else echo "FALHOU  $1"; failed=1; fi; }
swaybg -c '#ff0000' > /dev/null 2>&1 & background=$!
drawn_ok "a barra desenhada de ponta a ponta" HEADLESS-2 1280 1
swaymsg -q 'output HEADLESS-1 disable, output HEADLESS-2 disable'; sleep 0.5
swaymsg -q 'output HEADLESS-1 resolution 1920x1080 scale 1.5, output HEADLESS-2 resolution 2560x1440 scale 2'
swaymsg -q 'output HEADLESS-1 enable, output HEADLESS-2 enable'
expect "as telas voltam com outra resolução e escala" "HEADLESS-1:26 HEADLESS-2:26"
drawn_ok "a barra na resolução e na escala novas (1,5)" HEADLESS-1 1920 1.5
drawn_ok "a barra na resolução e na escala novas (2)" HEADLESS-2 2560 2
swaymsg -q output HEADLESS-2 unplug; sleep 0.5
swaymsg -q create_output
expect "a tela volta em outra entrada" "HEADLESS-1:26 HEADLESS-5:26"
drawn_ok "a barra na tela da outra entrada, sem a escala da de antes" HEADLESS-5 1280 1
swaymsg -q 'output HEADLESS-5 resolution 1600x900 scale 1.25'
drawn_ok "a barra acompanha a escala mudada com a tela ligada" HEADLESS-5 1600 1.25
kill $background
if kill -0 $bar 2>/dev/null; then echo "ok      a barra segue no ar"; else echo "FALHOU  a barra caiu"; failed=1; fi
swaymsg -q exit
gone() { ! kill -0 $bar 2>/dev/null; }
if wait_for gone; then echo "ok      a barra sai com o Sway"; else echo "FALHOU  a barra ficou sem o Sway"; kill $bar; failed=1; fi
dead() { ! kill -0 "$(cat /tmp/clock-pid)" 2>/dev/null; }
if wait_for dead; then echo "ok      o programa do módulo sai com a barra"; else echo "FALHOU  o relógio ficou"; failed=1; fi
[ $failed = 0 ] || cat /tmp/topbar.log
exit $failed
