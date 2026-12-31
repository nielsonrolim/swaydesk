#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa o app Telas (swaydesk-displays) e o serviço de perfis num Sway headless com dois monitores. Roda dentro
# do contêiner swaydesk-smoke:debian13, com o repositório em /repo, o binário em /bin, o wtype em /bin e uma
# pasta gravável em /out (as capturas):
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) -v /etc/passwd:/etc/passwd:ro -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-displays:/bin/swaydesk-displays:ro \
#     -v /caminho/do/wtype:/bin/wtype:ro -v /tmp/out:/out swaydesk-smoke:debian13 /repo/rust/scripts/headless-displays.sh
#
# O serviço: sem perfil, nada muda; com perfil, aplica ao subir; um monitor novo (create_output) muda o
# conjunto; tirá-lo (unplug) volta ao perfil do par; uma mudança à mão com o mesmo conjunto fica; o reload
# reaplica; sem nenhuma tela ligada, o apply liga todas. O app: Aplicar e Esc desfaz; Aplicar e o tempo esgotado desfaz; fechar a janela ou o SIGTERM com a pergunta aberta desfaz, e depois de um SIGKILL o app desfaz ao abrir, e o serviço no reload e no apply; Aplicar e Manter grava o perfil
# e o 90-displays.conf. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.config/sway/config.d" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x800 position 0 0\noutput HEADLESS-2 resolution 1024x768 position 1280 0\n' > /tmp/sway.conf
printf 'include %s/.config/sway/config.d/*\n' "$HOME" >> /tmp/sway.conf
# Os casos contam linhas destes registros, que só crescem: os de uma rodada anterior na mesma pasta entrariam na conta
rm -f /out/daemon.log /out/second.log /out/app.log
sway -c /tmp/sway.conf > /out/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
hold_keyboard
eval "$(dbus-daemon --session --fork --print-address=1 | sed 's/^/export DBUS_SESSION_BUS_ADDRESS=/')"

failed=0
expect() {
  if [ "$2" = "$3" ]; then printf 'ok      %s\n' "$1"; else printf 'FALHOU  %s: obtido "%s", esperado "%s"\n' "$1" "$3" "$2"; failed=1; fi
}
# "HEADLESS-1:0,0 HEADLESS-2:1280,0": as ligadas, com a posição
layout() {
  swaymsg -r -t get_outputs | python3 -c 'import json,sys
print(" ".join(sorted("%s:%d,%d" % (o["name"], o["rect"]["x"], o["rect"]["y"]) for o in json.load(sys.stdin) if o["active"])))'
}
scale_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['scale'] for o in json.load(sys.stdin) if o['name']=='$1'][0])"; }
key_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys
o=[o for o in json.load(sys.stdin) if o['name']=='$1'][0]
print(' '.join(x or 'Unknown' for x in (o['make'], o['model'], o['serial'])))"; }
wait_layout() {  # espera até 5 s pelo layout
  for _ in $(seq $ticks); do [ "$(layout)" = "$1" ] && break; sleep 0.1; done
  layout
}
profiles=$HOME/.config/swaydesk/displays.json
# Um perfil: pares "chave x y" das ligadas
write_profile() {
  python3 - "$profiles" "$@" <<'EOF'
import json, os, sys
path, args = sys.argv[1], sys.argv[2:]
outputs = {}
for i in range(0, len(args), 3):
    outputs[args[i]] = {"enabled": True, "position": [int(args[i + 1]), int(args[i + 2])], "scale": 1.0,
                        "transform": "normal", "adaptive_sync": False}
os.makedirs(os.path.dirname(path), exist_ok=True)
old = json.load(open(path)) if os.path.exists(path) else {"version": 1, "profiles": []}
old["profiles"].append({"outputs": outputs})
json.dump(old, open(path, "w"))
EOF
}
k1=$(key_of HEADLESS-1) k2=$(key_of HEADLESS-2)
# Dois monitores iguais sem número de série: a porta desempata
[ "$k1" = "$k2" ] && k1="$k1#HEADLESS-1" k2="$k2#HEADLESS-2"

# --- O serviço ---
/bin/swaydesk-displays daemon 2>>/out/daemon.log & daemon=$!
sleep 1
expect "sem perfil, o layout do Sway fica" "HEADLESS-1:0,0 HEADLESS-2:1280,0" "$(layout)"
kill $daemon; wait $daemon 2>/dev/null
write_profile "$k1" 1024 0 "$k2" 0 0
/bin/swaydesk-displays daemon 2>>/out/daemon.log & daemon=$!
expect "com perfil, aplica ao subir" "HEADLESS-1:1024,0 HEADLESS-2:0,0" "$(wait_layout 'HEADLESS-1:1024,0 HEADLESS-2:0,0')"
# Um segundo serviço sai na hora com o 4 (resident::EXIT_ANOTHER_INSTANCE): a unidade do systemd não o reinicia
# ao lado do primeiro (RestartPreventExitStatus=4), e o laço da sessão segue tentando
/bin/swaydesk-displays daemon 2>/out/second.log; expect "um segundo serviço sai na hora, com o 4" "4" "$?"
expect "e diz qual cópia está no ar" "1" "$(grep -c 'another instance is running' /out/second.log)"
cat /out/second.log >> /out/daemon.log
swaymsg -q create_output; sleep 1.5
expect "um monitor novo, sem perfil para o trio: nada muda nos dois" "HEADLESS-1:1024,0 HEADLESS-2:0,0 HEADLESS-3:2304,0" "$(layout)"
swaymsg -q output HEADLESS-1 pos 0 0, output HEADLESS-2 pos 1280 0, output HEADLESS-3 pos 2304 0
swaymsg -q output HEADLESS-3 unplug
expect "tirar o monitor volta ao perfil do par" "HEADLESS-1:1024,0 HEADLESS-2:0,0" "$(wait_layout 'HEADLESS-1:1024,0 HEADLESS-2:0,0')"
swaymsg -q output HEADLESS-1 pos 0 0, output HEADLESS-2 pos 1280 0; sleep 1.5
expect "uma mudança à mão com o mesmo conjunto fica" "HEADLESS-1:0,0 HEADLESS-2:1280,0" "$(layout)"
swaymsg -q reload
expect "o reload reaplica o perfil" "HEADLESS-1:1024,0 HEADLESS-2:0,0" "$(wait_layout 'HEADLESS-1:1024,0 HEADLESS-2:0,0')"
# A rede de segurança: um trio sem perfil, todas desligadas; o apply (o da tampa) liga todas
swaymsg -q create_output; sleep 1.5
# O nome novo: os números das saídas tiradas não voltam
extra=$(swaymsg -r -t get_outputs | python3 -c 'import json,sys; print([o["name"] for o in json.load(sys.stdin) if o["name"] not in ("HEADLESS-1","HEADLESS-2")][0])')
swaymsg -q output HEADLESS-1 disable, output HEADLESS-2 disable, output $extra disable; sleep 1
expect "as três desligadas" "0" "$(layout | wc -w)"
/bin/swaydesk-displays apply 2>>/out/daemon.log
expect "sem nenhuma tela ligada, o apply liga todas" "3" "$(layout | wc -w)"
# O apply também é chamado à mão e por scripts, não só pela tampa: o log diz "apply"
expect "o log do apply diz apply, não lid" "1 0" "$(grep -c 'turned every screen on (apply)' /out/daemon.log) $(grep -c '(lid)' /out/daemon.log)"
swaymsg -q output $extra unplug
expect "e o par volta ao perfil" "HEADLESS-1:1024,0 HEADLESS-2:0,0" "$(wait_layout 'HEADLESS-1:1024,0 HEADLESS-2:0,0')"
applied=$(grep -c "applied the profile" /out/daemon.log)
sleep 2
expect "sem laço: nada aplicado depois" "$applied" "$(grep -c "applied the profile" /out/daemon.log)"

# --- O app ---
windows() { swaymsg -t get_tree | grep -c '"app_id": "org.swaydesktop.Displays"'; }
app() { env GTK_A11Y=none G_DEBUG=fatal-criticals /bin/swaydesk-displays >> /out/app.log 2>&1 & }
# Um Shift vai antes, também com o teclado do hold_keyboard: não custa nada
keys() { wtype -k Shift_L "$@"; }
# O foco começa na lista das telas; sem modos (as saídas headless), a Resolução e a Taxa ficam desligadas:
# Tab vai à Ligada e depois à Escala. Page_Up soma 0,25 à escala, e Ctrl+Enter aplica
set_scale_up() {
  keys -k Tab -k Tab; sleep 0.3
  keys -k Page_Up -k Page_Up; sleep 0.5
}
apply() { keys -M ctrl -k Return -m ctrl; }
app
for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done
sleep 1.5
expect "a janela abre" "1" "$(windows)"
grim /out/displays-1-open.png
app; sleep 1.5
expect "abrir de novo não abre outra" "1" "$(windows)"
# A primeira da lista do app é a primeira do Sway
first=$(swaymsg -r -t get_outputs | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["name"])')
before=$(scale_of $first)
set_scale_up; grim /out/displays-2-edited.png
apply; sleep 1.5
grim /out/displays-3-confirm.png
expect "Aplicar muda na hora" "1.5" "$(scale_of $first)"
keys -k Escape; sleep 1.5
expect "Esc desfaz" "$before" "$(scale_of $first)"
# A mudança continua na janela depois de desfazer: Aplicar de novo e esperar o tempo
apply; sleep 1.5
expect "Aplicar de novo" "1.5" "$(scale_of $first)"
sleep 17
expect "sem resposta em 15 s, volta sozinho" "$before" "$(scale_of $first)"
grim /out/displays-4-reverted.png
# A janela some com a pergunta aberta: o layout sem confirmar não pode ficar (uma tela apagada ou na escala errada
# é o caso para que a contagem existe). Fechar a janela pelo Sway (Super+Q) não a fecha enquanto a pergunta modal
# está aberta (a contagem segue); o SIGTERM desfaz na hora; depois de um SIGKILL (um crash), a próxima vez que o
# app abre desfaz pelo arquivo pendente do XDG_RUNTIME_DIR
pending=$XDG_RUNTIME_DIR/sway-displays-pending.json
app_gone() { for _ in $(seq $ticks); do pgrep -u "$(id -u)" -f '/bin/swaydesk-displays$' > /dev/null || return 0; sleep 0.1; done; return 1; }
reopen() { app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5; set_scale_up; }
apply; sleep 1.5
expect "Aplicar antes de fechar a janela" "1.5" "$(scale_of $first)"
swaymsg -q '[app_id="org.swaydesktop.Displays" title="^Displays$"] kill'; sleep 1
expect "fechar a janela pelo Sway com a pergunta aberta: a janela e a pergunta ficam" "2" "$(windows)"
keys -k Escape; sleep 1.5
expect "e a pergunta ainda desfaz" "$before no" "$(scale_of $first) $([ -e "$pending" ] && echo yes || echo no)"
apply; sleep 1.5
expect "Aplicar antes do SIGTERM" "1.5" "$(scale_of $first)"
pkill -u "$(id -u)" -TERM -f '/bin/swaydesk-displays$'
app_gone; sleep 1
expect "o SIGTERM com a pergunta aberta desfaz" "$before" "$(scale_of $first)"
reopen; apply; sleep 1.5
expect "Aplicar antes do SIGKILL" "1.5" "$(scale_of $first)"
pkill -u "$(id -u)" -KILL -f '/bin/swaydesk-displays$'
app_gone; sleep 1
expect "o SIGKILL não deixa desfazer (fica o arquivo pendente)" "1.5 yes" "$(scale_of $first) $([ -e "$pending" ] && echo yes || echo no)"
app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 2.5
expect "a próxima vez que o app abre, desfaz o que ficou pendente" "$before no" "$(scale_of $first) $([ -e "$pending" ] && echo yes || echo no)"
grim /out/displays-4b-restored-on-start.png
# O serviço também consome o arquivo pendente (o app pode não abrir de novo, e a tela pode estar apagada): no
# reload e no apply (a tampa). Sem perfil para o par, só o arquivo desfaz; com a pergunta aberta, o serviço não mexe.
# O reload do Sway já volta a escala pelo config: nele, conta o arquivo consumido e a linha do serviço
mv "$profiles" "$profiles.bak"
undone() { grep -c "a preview was left without an answer: undoing" /out/daemon.log; }
set_scale_up; apply; sleep 1.5
swaymsg -q reload; sleep 1.5
expect "o reload com a pergunta aberta não consome o arquivo" "yes 0" "$([ -e "$pending" ] && echo yes || echo no) $(undone)"
pkill -u "$(id -u)" -KILL -f '/bin/swaydesk-displays$'
app_gone; sleep 1
swaymsg -q reload; sleep 2
expect "depois de um SIGKILL, o reload consome o arquivo pendente" "$before no 1" "$(scale_of $first) $([ -e "$pending" ] && echo yes || echo no) $(undone)"
reopen; apply; sleep 1.5
pkill -u "$(id -u)" -KILL -f '/bin/swaydesk-displays$'
app_gone; sleep 1
/bin/swaydesk-displays apply 2>>/out/daemon.log
expect "depois de um SIGKILL, o apply (a tampa) desfaz pelo arquivo pendente" "$before no" "$(scale_of $first) $([ -e "$pending" ] && echo yes || echo no)"
mv "$profiles.bak" "$profiles"
app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5
set_scale_up
apply; sleep 1.5
# Na pergunta, o foco começa no Desfazer: Tab vai ao Manter
keys -k Tab -k Return; sleep 1.5
expect "Manter fica" "1.5" "$(scale_of $first)"
grim /out/displays-5-kept.png
expect "Manter grava o perfil do par" "1.5" "$(python3 -c "import json
p=json.load(open('$profiles'))['profiles']
k='$k1' if '$first'=='HEADLESS-1' else '$k2'
print([x for x in p if sorted(x['outputs'])==sorted(['$k1','$k2'])][0]['outputs'][k]['scale'])")"
conf=$HOME/.config/sway/config.d/90-displays.conf
expect "Manter grava o 90-displays.conf" "1" "$(grep -c "output $first enable .* scale 1.5 " "$conf")"
# VRR e tearing: os interruptores depois da Rotação. Da lista das telas: Ligada, Escala, Rotação, VRR, Tearing
tearing_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['allow_tearing'] for o in json.load(sys.stdin) if o['name']=='$1'][0])"; }
pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; app_gone
toggle_tearing() { keys -k Tab -k Tab -k Tab -k Tab -k Tab; sleep 0.3; keys -k space; sleep 0.5; }
app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5
expect "o perfil de antes não tem tearing: desligado" "False" "$(tearing_of $first)"
toggle_tearing; grim /out/displays-5b-tearing.png
apply; sleep 1.5
expect "Aplicar liga o tearing" "True" "$(tearing_of $first)"
keys -k Escape; sleep 1.5
expect "Esc desfaz o tearing" "False" "$(tearing_of $first)"
apply; sleep 1.5
keys -k Tab -k Return; sleep 1.5
expect "Manter fica com o tearing" "True" "$(tearing_of $first)"
expect "Manter grava o tearing no 90-displays.conf" "1" "$(grep -c "output $first enable .* allow_tearing yes" "$conf")"
expect "e no perfil" "1" "$(grep -c '"allow_tearing": true' "$profiles")"
# VRR: antes do 1.12 o Sway não diz se o monitor aceita (o interruptor aparece), e a saída headless não o liga: volta a
# desligado, com o aviso e sem a pergunta
pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; app_gone
app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5
keys -k Tab -k Tab -k Tab -k Tab; sleep 0.3; keys -k space; sleep 0.5
grim /out/displays-5c-vrr.png
apply; sleep 2.5
grim /out/displays-5d-vrr-refused.png
expect "VRR que o Sway não liga: sem a pergunta, a janela é uma só" "1" "$(windows)"
expect "e nada fica pendente" "no" "$([ -e "$pending" ] && echo yes || echo no)"
expect "o log diz que não ligou" "1" "$(grep -c 'Could not turn VRR on for this monitor' /out/app.log)"
# VRR junto com outra mudança (a escala): a pergunta vem, com o aviso, e o Esc desfaz a escala
pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; app_gone
app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5
set_scale_up; keys -k Tab -k Tab; sleep 0.3; keys -k space; sleep 0.5
apply; sleep 3.5
grim /out/displays-5e-vrr-and-scale.png
expect "VRR recusado com outra mudança: a pergunta vem" "2" "$(windows)"
expect "com a outra mudança aplicada" "2.0" "$(scale_of $first)"
expect "e o VRR desligado" "disabled" "$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['adaptive_sync_status'] for o in json.load(sys.stdin) if o['name']=='$first'][0])")"
keys -k Escape; sleep 1.5
expect "Esc desfaz a escala" "1.5" "$(scale_of $first)"
# Um modo e uma escala postos à mão ficam até o reload (o app Tema faz um ao aplicar); aí o perfil volta
mode_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys; m=[o['current_mode'] for o in json.load(sys.stdin) if o['name']=='$1'][0]; print(f\"{m['width']}x{m['height']}\")"; }
kept_mode=$(mode_of $first)
swaymsg -q output $first mode 800x600 scale 1; sleep 1.5
expect "o modo posto à mão fica sem reload" "800x600 1.0" "$(mode_of $first) $(scale_of $first)"
swaymsg -q reload; sleep 1.5
expect "o reload volta ao modo e à escala guardados" "$kept_mode 1.5" "$(mode_of $first) $(scale_of $first)"
# O monitor principal: só aparece com o serviço das áreas por monitor valendo (aqui, só o arquivo dele) e dois monitores. O padrão é o mais
# à esquerda; ligar o interruptor no outro põe nele a marca ★ do mapa, e o Aplicar grava a chave: sem pergunta se é a única mudança, no Manter
# se o layout também mudou
config=$HOME/.config/swaydesk/config.toml
main_key() { grep -c '^primary_monitor = ' "$config" 2>/dev/null || true; }
right=$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print(max((o['rect']['x'], o['name']) for o in json.load(sys.stdin) if o['active'])[1])")
open_on() {
  pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; app_gone
  swaymsg -q focus output "$1"
  app; for _ in $(seq $ticks); do [ "$(windows)" = 1 ] && break; sleep 0.1; done; sleep 1.5
}
open_on_right() { open_on "$right"; }
toggle_main() { keys -k Tab -k Tab -k Tab -k Tab -k Tab -k Tab; sleep 0.3; keys -k space; sleep 1; }
printf '# meu\naccent = "#3584e4"\n\n[enabled]\ndock = true\n' > "$config"
open_on_right; toggle_main; grim /out/displays-5e-no-main.png
expect "sem o serviço das áreas por monitor, não há monitor principal a escolher" "0" "$(main_key)"
areas=$XDG_RUNTIME_DIR/swaydesk-workspaces-$(basename "$SWAYSOCK").json
left=$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print(min((o['rect']['x'], o['name']) for o in json.load(sys.stdin) if o['active'])[1])")
in_force() { printf '{"groups":[{"output":"%s","group":0},{"output":"%s","group":1}]}' "$left" "$right" > "$areas"; }
in_force
sed -i 's/^accent.*/&\nprimary_monitor = "nenhum"  # a TV/' "$config"
open_on_right; grim /out/displays-5f-main-before.png
toggle_main; grim /out/displays-5g-main-after.png
expect "o interruptor sozinho não grava nada" "1" "$(grep -c '^primary_monitor = "nenhum"' "$config")"
open_on_right
expect "nem ao fechar sem o Aplicar" "1" "$(grep -c '^primary_monitor = "nenhum"' "$config")"
toggle_main; swaymsg -q output "$right" disable; sleep 1.5; swaymsg -q output "$right" enable; sleep 1.5; apply; sleep 1.5
expect "a tela escolhida sai: a escolha se perde" "1 1" "$(grep -c '^primary_monitor = "nenhum"' "$config") $(windows)"
# O layout muda por fora com a escolha pendente: o Aplicar grava só ela, sem trazer o layout de antes
open_on_right; toggle_main; old_scale=$(scale_of "$left"); swaymsg -q output "$left" scale 1.25; sleep 1.5; apply; sleep 1.5
expect "uma mudança feita por fora não vira do app" "1 1.25 1" "$(windows) $(scale_of "$left") $(grep -c "^primary_monitor = \"$right\"" "$config")"
swaymsg -q output "$left" scale "$old_scale"; sed -i 's/^primary_monitor.*/primary_monitor = "nenhum"  # a TV/' "$config"
# O VRR que o Sway não liga era a única outra mudança
open_on_right; keys -k Tab -k Tab -k Tab -k Tab; sleep 0.3; keys -k space; sleep 0.5; keys -k Tab -k Tab; sleep 0.3; keys -k space; sleep 1; apply; sleep 2.5
grim /out/displays-5f-main-and-vrr.png
expect "com o VRR recusado, o principal é gravado" "1 1" "$(windows) $(grep -c "^primary_monitor = \"$right\"" "$config")"
sed -i 's/^primary_monitor.*/primary_monitor = "nenhum"  # a TV/' "$config"
open_on_right; set_scale_up; keys -k Tab -k Tab -k Tab -k Tab; sleep 0.3; keys -k space; sleep 1; apply; sleep 1.5
grim /out/displays-5f-main-and-scale.png
expect "com o layout também mudado, a pergunta vem e nada é gravado ainda" "2 1" "$(windows) $(grep -c '^primary_monitor = "nenhum"' "$config")"
keys -k Escape; sleep 1.5
expect "o Desfazer não grava" "1" "$(grep -c '^primary_monitor = "nenhum"' "$config")"
apply; sleep 1.5; keys -k Tab -k Return; sleep 1.5; grim /out/displays-5f-main-kept.png
expect "e o Manter grava" "1" "$(grep -c "^primary_monitor = \"$right\"" "$config")"
sed -i 's/^primary_monitor.*/primary_monitor = "nenhum"  # a TV/' "$config"
# O principal antigo desligado no mesmo Aplicar: sobra uma tela só, e a escolha ainda vale
cp "$profiles" /tmp/profiles-before; cp "$conf" /tmp/conf-before
places=$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print(', '.join('output %s enable position %d %d' % (o['name'], o['rect']['x'], o['rect']['y']) for o in json.load(sys.stdin)))")
open_on "$left"; keys -k Tab; sleep 0.3; keys -k space; sleep 0.5; keys -M shift -k ISO_Left_Tab -m shift; sleep 0.3
keys -k space; sleep 0.7; [ "$left" = "$first" ] && keys -k Down || keys -k Up; sleep 0.3; keys -k Return; sleep 0.7
toggle_main; grim /out/displays-5f-main-old-off.png; apply; sleep 2; keys -k Tab -k Return; sleep 2
expect "com o antigo desligado junto, a escolha também é gravada" "False 1" "$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['active'] for o in json.load(sys.stdin) if o['name']=='$left'][0])") $(grep -c "^primary_monitor = \"$right\"" "$config")"
mv /tmp/profiles-before "$profiles"; mv /tmp/conf-before "$conf"; swaymsg -q "$places"; sleep 1.5
sed -i 's/^primary_monitor.*/primary_monitor = "nenhum"  # a TV/' "$config"
open_on_right; toggle_main; apply; sleep 1.5; grim /out/displays-5g-main-applied.png
expect "o Aplicar grava o monitor principal, antes das tabelas" "primary_monitor = \"$right\"  # a TV" "$(sed '/^\[/,$d' "$config" | grep '^primary_monitor')"
expect "e o resto do config.toml fica" "# meu|accent = \"#3584e4\"|[enabled]|dock = true" "$(grep -v '^primary_monitor\|^$' "$config" | paste -sd'|')"
expect "sem a pergunta, e nada fica pendente" "1 no" "$(windows) $([ -e "$pending" ] && echo yes || echo no)"
# O serviço desliga com a página aberta: a linha some sem reabrir
sed -i '/^primary_monitor/d' "$config"; swaymsg -q focus output "$right"
rm "$areas"; sleep 1; grim /out/displays-5h-main-gone.png; in_force
printf '[enabled]\nworkspaces_per_monitor = false\n' > "$config"
open_on_right; toggle_main
expect "com as áreas por monitor desligadas, também não há o que escolher" "0" "$(main_key)"
rm "$config" "$areas"
# Com uma tela só, desligá-la é recusado com o aviso (a captura mostra a mensagem)
pkill -f '/bin/swaydesk-displays$'; sleep 0.5
other=$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['name'] for o in json.load(sys.stdin) if o['name']!='$first'][0])")
swaymsg -q output $other disable, output $first scale 1; sleep 1
app; sleep 2
# Da lista das telas (a primeira) ao interruptor Ligada, e espaço
keys -k Tab; sleep 0.3; keys -k space; sleep 1
grim /out/displays-6-last-screen.png
expect "a última tela ligada continua ligada" "1" "$(layout | wc -w)"
expect "nenhum aviso do GTK" "0" "$(grep -c -i 'critical\|warning' /out/app.log)"
pkill -u "$(id -u)" -f '/bin/swaydesk-displays$'; app_gone
kill $daemon 2>/dev/null; wait $daemon 2>/dev/null

# Duas placas de vídeo de mentira (o SWAYDESK_DRM_ROOT) e um logind de mentira num barramento próprio: ao acordar, só o
# monitor da segunda placa é desligado e religado
drm=/tmp/drm
for card in "card1 i915 $first" "card0 nvidia $other"; do
  set -- $card
  mkdir -p "$drm/$1/device/power" "$drm/$1-$3"
  echo active > "$drm/$1/device/power/runtime_status"
  ln -s "../../bus/pci/drivers/$2" "$drm/$1/device/driver"
done
export DBUS_SYSTEM_BUS_ADDRESS=$(dbus-daemon --session --fork --print-address=1)
cat > /tmp/logind.py <<'PY'
import sys, time
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
Gio.bus_own_name_on_connection(bus, "org.freedesktop.login1", 0, None, None)
end = time.time() + 1
while time.time() < end:
    GLib.MainContext.default().iteration(False)
    time.sleep(0.02)
bus.emit_signal(None, "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "PrepareForSleep",
                GLib.Variant("(b)", (sys.argv[1] == "down",)))
bus.flush_sync(None)
PY
swaymsg -q output $other enable; sleep 1
SWAYDESK_DRM_ROOT=$drm WLR_DRM_DEVICES=/dev/dri/card1:/dev/dri/card0 swaydesk-displays daemon 2> /out/two-cards.log &
daemon=$!
sleep 2
# A energia das duas, a cada 0,2 s, por $1 segundos: "off" se alguma vez apagou
powers() {
  local n
  : > /tmp/powers
  for (( n = 0; n < $1 * 5; n++ )); do
    swaymsg -r -t get_outputs | python3 -c "import json,sys; [print(o['name'], o['power']) for o in json.load(sys.stdin)]" >> /tmp/powers
    sleep 0.2
  done
}
went_off() { grep -q "^$1 False" /tmp/powers && echo off || echo on; }
python3 /tmp/logind.py down; powers 3
expect "ao ir dormir, nada muda" "on on" "$(went_off $first) $(went_off $other)"
python3 /tmp/logind.py up; powers 14
expect "ao acordar, o monitor da NVIDIA é religado, e a tela da principal não pisca" "on off" "$(went_off $first) $(went_off $other)"
expect "e o log diz que conferiu" "1" "$(grep -c 'after sleep: done' /out/two-cards.log)"
expect "ele termina aceso" "True" "$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['power'] for o in json.load(sys.stdin) if o['name']=='$other'][0])")"
ln -sfn ../../bus/pci/drivers/amdgpu "$drm/card0/device/driver"
python3 /tmp/logind.py up; powers 11
expect "numa placa de outro driver, acordada, nada muda" "on on" "$(went_off $first) $(went_off $other)"
# A recuperação não segura o serviço: sem nenhuma tela no meio dela, o resgate age logo
ln -sfn ../../bus/pci/drivers/nvidia "$drm/card0/device/driver"
python3 /tmp/logind.py up; sleep 1.5
swaymsg -q 'output * disable'; sleep 3
expect "sem nenhuma tela durante a recuperação, a rede de segurança não espera" "yes" "$([ -n "$(layout)" ] && echo yes || echo no)"
sleep 12
# A lista das saídas de que o resgate desistiu: a que acende no reload sai dela
printf '%s\n%s\n' "$SWAYSOCK" "$other" > "$XDG_RUNTIME_DIR/sway-displays-given-up"
swaymsg -q "output $other enable; output $other power on"; sleep 1; swaymsg -q reload; sleep 2
expect "uma saída que voltou a acender deixa de ser desistida" "no" "$([ -e "$XDG_RUNTIME_DIR/sway-displays-given-up" ] && echo yes || echo no)"
expect "e continua ligada" "True" "$(swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['active'] for o in json.load(sys.stdin) if o['name']=='$other'][0])")"
# A que não acende (aqui, um power off no config) volta a ficar desligada no reload, com a tela da principal ligada
printf '%s\n%s\n' "$SWAYSOCK" "$other" > "$XDG_RUNTIME_DIR/sway-displays-given-up"
echo "output $other power off" > "$HOME/.config/sway/config.d/99-dark.conf"
swaymsg -q reload; sleep 3
active_of() { swaymsg -r -t get_outputs | python3 -c "import json,sys; print([o['active'] for o in json.load(sys.stdin) if o['name']=='$1'][0])"; }
expect "o reload não traz de volta a saída que continua apagada" "True False" "$(active_of $first) $(active_of $other)"
expect "e ela continua na lista" "yes" "$([ -e "$XDG_RUNTIME_DIR/sway-displays-given-up" ] && echo yes || echo no)"
kill $daemon 2>/dev/null
exit $failed
