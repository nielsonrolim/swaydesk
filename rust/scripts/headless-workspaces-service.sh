#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# O serviço das áreas por monitor (swaydesk-workspaces) diante do que o cerca: um monitor que sai logo depois de uma área nascer,
# a escuta dos eventos que morre, e um config.toml com um erro:
#
#   docker run --rm --network none --memory 2g -u 64000 -v $PWD:/repo:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-workspaces:/bin/swaydesk-workspaces:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-workspaces-service.sh
set -u
. /repo/rust/scripts/lib-wait.sh
. /repo/rust/scripts/lib-workspaces.sh
# As respostas do Sway ao serviço, que se podem deixar lentas (/tmp/slow)
cat >/tmp/ws-bin/swaymsg <<'S'
#!/bin/bash
if [[ -n ${FROM_WS-} && -e /tmp/slow && "$*" == *get_* ]]; then sleep 0.4; fi
exec /usr/bin/swaymsg "$@"
S
chmod +x /tmp/ws-bin/swaymsg
one=HEADLESS-1 two=HEADLESS-2
go() { m focus output "$1"; $ws go "$2"; }
none() { [ -z "$(tree)" ]; }
start() { FROM_WS=1 $ws daemon 2>>/tmp/ws.log & sleep 3; }
running() { pgrep -u "$(id -u)" -f "$ws daemon" >/dev/null && echo yes || echo no; }
file() { ls "$XDG_RUNTIME_DIR"/swaydesk-workspaces-*.json 2>/dev/null | wc -l; }
start

# --- O monitor sai enquanto o serviço ainda lê as áreas, porque uma acabou de nascer e sumir: as dele não são "levadas pela pessoa"
# Uma que a pessoa levou antes de ele sair fica na tela em que ela a pôs, com o número dessa tela
came() { $ws go 7; }
emptied() { $ws go 4; }
taken() { m move workspace to output $one; }
for what in came emptied taken; do
  # A que a pessoa levou só conta depois que o serviço leu as áreas: menos de um segundo entre o atalho e o cabo
  for after in $([ $what = taken ] && echo 1.2 || echo 0.2 0.6); do
    go $one 3; win a1; go $two 3; win b1; $ws go 4; win t1; [ $what = emptied ] && $ws go 7; sleep 2
    touch /tmp/slow; $what; sleep $after; m output $two disable; sleep 3; rm /tmp/slow; settle; settle
    m output $two enable; settle
    moved=14:4@2:t1; [ $what = taken ] && moved=
    want "a monitor that leaves $after s after a workspace: $what" "$(echo 13:3@2:b1 $moved 3@1:a1 $([ $what = taken ] && echo 4@1:t1))" "$(state | tr ' ' '\n' | grep -v ':$' | xargs)"
    m '[app_id="^(a1|b1|t1)$"] kill'; wait_for none; go $two 3; go $one 3; sleep 1
  done
done

# --- Só a escuta dos eventos morre, com o Sway no ar: o serviço sai com erro, e o arquivo fica para o que a sessão reabre
go $two 3; sleep 1; pkill -u "$(id -u)" -f 'swaymsg.*subscribe'; sleep 1
want "only the event reader dies: the state stays" "no 1" "$(running) $(file)"
start; go $two 4; want "and the next one goes on" "14:4@2" "$(onto)"

# --- Um erro de digitação no config.toml não liga nem desliga nada; ao abrir com ele, vale a linha que desliga
config() { printf '%b' "$1" >"$conf"; m reload; settle; }
config '[enabled]\nworkspaces_per_monitor = true\ndock = \n'; go $two 3; want "a typo in config.toml: still on" "13:3@2" "$(onto)"
config '[enabled]\nworkspaces_per_monitor = false\n'; want "turned off: no state" "0" "$(file)"
config '[enabled]\nworkspaces_per_monitor = false\ndock = \n'; want "and with a typo: still off" "0" "$(file)"
pkill -u "$(id -u)" -f "$ws daemon"; sleep 0.5; start; want "also when it starts" "yes 0" "$(running) $(file)"
config ''; want "the file mended: on again" "1" "$(file)"

echo "--- log"; cat /tmp/ws.log
swaymsg exit >/dev/null 2>&1; sleep 1
want "Sway ends: the service too, and no state is left" "no 0" "$(running) $(file)"
wait $sway_pid
echo "failures: $fails"
[ "$fails" = 0 ]
