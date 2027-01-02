#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele: com o UID 64000, e não o seu,
# o pgrep -u da sua sessão não os acha.
# A volta da suspensão com a tampa fechada e o monitor numa segunda placa, da NVIDIA: se ele continua preto depois das tentativas, a tela
# interna acende; quando ele volta, ela apaga. As placas, a tampa e o logind são de mentira. Roda como o headless-displays-lid.sh, com o mesmo
# docker run (/bin/swaydesk-displays, o passwd com o UID 64000 e /out). Leva cerca de 1 min: as tentativas são as de verdade.
# Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-lid.sh

both="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,1024x768" outer="HEADLESS-2:1280,0,1024x768"
drm=/tmp/drm
for card in "card1 i915 HEADLESS-1" "card0 nvidia HEADLESS-2"; do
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
session = "org.freedesktop.login1.Session"
if sys.argv[1] in ("here", "away"):  # a sessão volta à tela, ou é outra que mudou
    node = Gio.DBusNodeInfo.new_for_xml('<node><interface name="%s"><property name="Active" type="b" access="read"/></interface></node>' % session)
    bus.register_object("/org/freedesktop/login1/session/auto", node.interfaces[0], None,
                        lambda *_: GLib.Variant("b", sys.argv[1] == "here"), None)
Gio.bus_own_name_on_connection(bus, "org.freedesktop.login1", 0, None, None)
end = time.time() + 1
while time.time() < end:
    GLib.MainContext.default().iteration(False)
    time.sleep(0.02)
if sys.argv[1] in ("here", "away"):
    bus.emit_signal(None, "/org/freedesktop/login1/session/_32", "org.freedesktop.DBus.Properties", "PropertiesChanged",
                    GLib.Variant("(sa{sv}as)", (session, {"Active": GLib.Variant("b", True)}, [])))
    end = time.time() + float((sys.argv + ["2"])[2])  # o serviço pergunta se é a sessão dele
    while time.time() < end:
        GLib.MainContext.default().iteration(False)
        time.sleep(0.02)
else:
    bus.emit_signal(None, "/org/freedesktop/login1", "org.freedesktop.login1.Manager", "PrepareForSleep",
                    GLib.Variant("(b)", (sys.argv[1] == "down",)))
bus.flush_sync(None)
PY
# Uma placa que mostra um monitor não dorme: "suspended" é o monitor preto
nvidia() { echo "$1" > "$drm/card0/device/power/runtime_status"; }
logged() { [ "$(grep -c "$1" /out/daemon.log)" -ge "$2" ]; }
wait_log() { wait_for logged "$1" "$2" || wait_for logged "$1" "$2"; }  # as tentativas levam uns 20 s: dois prazos

# O Sway 1.11 tira todas as telas da lista com outra sessão na tela (Ctrl+Alt+F3): com /tmp/away, é o que o serviço lê
mkdir -p /tmp/fake; real=$(command -v swaymsg)
printf '#!/bin/sh\ncase " $* " in *" get_outputs "*) [ -e /tmp/away ] && { echo "[]"; exit; } ;; esac\nexec %s "$@"\n' "$real" > /tmp/fake/swaymsg
chmod +x /tmp/fake/swaymsg
touch_outputs() { swaymsg -q output HEADLESS-2 position 1280 0; }  # só um evento das telas
by_hand() { swaymsg -q output HEADLESS-2 scale 2; sleep 1.5; }
scaled="HEADLESS-1:0,0,1280x800 HEADLESS-2:1280,0,512x384"
# O computador acorda, e a recuperação termina com o monitor ainda preto ("still dark") ou com imagem ("done")
wake_until() {
  local n; n=$(grep -c "after sleep: $1" /out/daemon.log)
  python3 /tmp/logind.py up; wait_log "after sleep: $1" $((n + 1))
}
lid open
start() { PATH=/tmp/fake:$PATH SWAYDESK_DRM_ROOT=$drm WLR_DRM_DEVICES=/dev/dri/card1:/dev/dri/card0 /bin/swaydesk-displays daemon 2>> /out/daemon.log & daemon=$!; sleep 1.5; }
start; lid closed
expect "fechada, só o monitor" "$outer" "$(wait_layout "$outer")"
nvidia suspended; python3 /tmp/logind.py up; sleep 2
expect "enquanto tenta, a interna espera" "$outer" "$(layout)"
wait_log 'after sleep: still dark: HEADLESS-2' 1
expect "o monitor continua preto: a interna acende" "$both" "$(wait_layout "$both")"
swaymsg -q reload; sleep 2
expect "e um reload não a apaga" "$both" "$(layout)"
kill $daemon; wait $daemon 2>/dev/null; start
expect "nem o serviço reaberto" "$both" "$(sleep 2; layout)"
# A inatividade apaga as telas, e a pessoa volta: o monitor pode ter voltado com a energia
swaymsg -q 'output * power off'; sleep 1.5; swaymsg -q 'output * power on'
expect "a energia volta e ele continua preto: a interna fica" "$both" "$(sleep 10; layout)"
swaymsg -q 'output * power off'; sleep 1.5; nvidia active; swaymsg -q 'output * power on'
expect "a energia volta e ele mostra imagem: a interna apaga" "$outer" "$(wait_layout "$outer")"
nvidia suspended; wake_until 'still dark'
expect "outra suspensão, outra vez preto" "$both" "$(wait_layout "$both")"
touch /tmp/away; touch_outputs; sleep 1.5; rm /tmp/away; touch_outputs
expect "nem ir a outra sessão e voltar, com o monitor ainda preto" "$both" "$(sleep 2.5; layout)"
nvidia active; wake_until done
expect "na suspensão seguinte ele volta: a interna apaga" "$outer" "$(wait_layout "$outer")"
lid open
expect "e acende ao abrir a tampa" "$both" "$(wait_layout "$both")"
# A tampa muda com o computador dormindo: nenhum aviso da tampa nem das telas, só o do logind ao acordar
printf 'state:      closed\n' > "$SWAYDESK_LID_ROOT/LID0/state"; sleep 1.5
expect "a tampa fechada durante a suspensão ainda não mudou nada" "$both" "$(layout)"
python3 /tmp/logind.py up
expect "ao acordar, a interna apaga" "$outer" "$(wait_layout "$outer")"
printf 'state:      open\n' > "$SWAYDESK_LID_ROOT/LID0/state"; python3 /tmp/logind.py up
expect "e volta ao acordar com a tampa já aberta" "$both" "$(wait_layout "$both")"
# A tampa abre com outra sessão na tela (Ctrl+Alt+F3): na volta não há aviso da tampa nem, no Sway 1.10, das telas
# O serviço reabre antes: a recuperação do monitor, da última suspensão, ainda mexeria nas telas, e isso o faria olhar a tampa
kill $daemon; wait $daemon 2>/dev/null; start
lid closed; expect "fechada outra vez" "$outer" "$(wait_layout "$outer")"
sleep 1.5  # os eventos de fechar acabam: nada mais faz o serviço olhar a tampa
printf 'state:      open\n' > "$SWAYDESK_LID_ROOT/LID0/state"; python3 /tmp/logind.py away
expect "enquanto a outra sessão está na tela, nada muda" "$outer" "$(sleep 1; layout)"
python3 /tmp/logind.py here
expect "na volta a esta sessão, a interna acende" "$both" "$(wait_layout "$both")"
# A interna que a pessoa ligou à mão com a tampa fechada fica: a volta à sessão não é a tampa a mexer
lid closed; wait_layout "$outer" > /dev/null; sleep 1.5; swaymsg -q output HEADLESS-1 enable; wait_for inner_on; sleep 1.5
python3 /tmp/logind.py here
expect "ligada à mão com a tampa fechada, continua acesa na volta a esta sessão" "yes" "$(sleep 2; inner_on && echo yes || echo no)"
lid open; sleep 1.5
# Com a tampa aberta e um arranjo de só o monitor: se ele volta preto, a interna acende; quando mostra imagem, vale o arranjo
write_profile 0 1280; python3 - "$profiles" "$k1" <<'PY'
import json, sys
path, key = sys.argv[1:]
data = json.load(open(path)); data["profiles"][0]["outputs"][key]["enabled"] = False
json.dump(data, open(path, "w"))
PY
swaymsg -q reload
expect "aberta, com um arranjo de só o monitor" "$outer" "$(wait_layout "$outer")"
nvidia suspended; wake_until 'still dark'
expect "o monitor volta preto com a tampa aberta: a interna acende" "yes" "$(wait_for inner_on && echo yes || echo no)"
swaymsg -q reload; sleep 2.5; kill $daemon; wait $daemon 2>/dev/null; start
nvidia active; wake_until done
expect "e apaga quando ele mostra imagem, também depois de um reload e com o serviço reaberto" "$outer" "$(wait_layout "$outer")"
# A interna que a pessoa ligou à mão antes de dormir não é deste serviço: continua acesa
sleep 4  # o serviço ainda confere se ela apagou, e a apagaria outra vez
swaymsg -q output HEADLESS-1 enable; wait_for inner_on; sleep 1.5
nvidia suspended; wake_until 'still dark'; sleep 2; nvidia active; wake_until done
expect "ligada à mão com um arranjo de só o monitor, fica quando ele volta a mostrar imagem" "yes" "$(sleep 2.5; inner_on && echo yes || echo no)"
# Uma mudança à mão com o arranjo das duas telas fica, o monitor volte preto ou não
write_profile 0 1280; swaymsg -q reload; wait_layout "$both" > /dev/null; sleep 1.5; by_hand
nvidia suspended; wake_until 'still dark'
expect "a escala posta à mão fica quando o monitor volta preto" "$scaled" "$(sleep 2.5; layout)"
nvidia active; wake_until done
expect "e quando ele mostra imagem outra vez" "$scaled" "$(sleep 2.5; layout)"
# Outra sessão na tela (Ctrl+Alt+F3) no meio de tudo isso: sem ver as telas, nada se sabe, e a recuperação recomeça na volta
kill $daemon; wait $daemon 2>/dev/null; rm "$profiles"; swaymsg -q output HEADLESS-2 scale 1; start
lid closed; wait_layout "$outer" > /dev/null; sleep 1.5
nvidia suspended; wake_until 'still dark'; wait_layout "$both" > /dev/null; sleep 1.5
nvidia active; python3 /tmp/logind.py here
expect "na volta a esta sessão o monitor mostra imagem: a interna apaga" "$outer" "$(wait_layout "$outer" > /dev/null; wait_layout "$outer")"
nvidia suspended; wake_until 'still dark'; wait_layout "$both" > /dev/null
touch /tmp/away; touch_outputs; sleep 1.5; python3 /tmp/logind.py up; sleep 30; rm /tmp/away; touch_outputs; python3 /tmp/logind.py here
expect "dormiu e acordou noutra sessão, e o monitor continua preto: a interna fica" "$both" "$(sleep 14; layout)"
nvidia active; wake_until done; wait_layout "$outer" > /dev/null; sleep 1.5
nvidia suspended; python3 /tmp/logind.py up; sleep 5; touch /tmp/away; touch_outputs; sleep 20; rm /tmp/away; touch_outputs; python3 /tmp/logind.py here
expect "foi a outra sessão no meio da recuperação: na volta ela recomeça, e a interna acende" "$both" "$(wait_layout "$both" > /dev/null; wait_layout "$both" > /dev/null; wait_layout "$both")"
nvidia active; wake_until done; wait_layout "$outer" > /dev/null; sleep 1.5
# No Sway 1.10 as telas continuam na lista, e a placa pode estar a mostrar a outra sessão
python3 /tmp/logind.py away 25 & other=$!; sleep 1; python3 /tmp/logind.py up; wait $other; nvidia suspended; python3 /tmp/logind.py here
expect "o mesmo com as telas ainda na lista" "$both" "$(wait_layout "$both" > /dev/null; wait_layout "$both" > /dev/null; wait_layout "$both")"
kill $daemon 2>/dev/null
exit $failed
