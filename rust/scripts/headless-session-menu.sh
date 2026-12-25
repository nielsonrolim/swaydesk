#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar. O host vê os processos dele, com o
# seu UID (o pgrep -u da sessão também os acha): uma grade, uma dock ou um lock esquecido confunde a sua sessão.
# Testa o menu da sessão (Rust e Python) num Sway headless, com o ponteiro virtual (swaydesk-vpointer).
# Roda dentro do contêiner swaydesk-smoke:debian13, com o repositório em /repo, os binários em /bin e uma
# pasta gravável em /out (as capturas):
#
#   docker run --rm --memory 10g --memory-swap 10g -u $(id -u):$(id -g) \
#     -v $PWD:/repo:ro -v $PWD/rust/target/debian13/release/swaydesk-session-menu:/bin/swaydesk-session-menu:ro \
#     -v $PWD/rust/target/debian13/release/swaydesk-vpointer:/bin/swaydesk-vpointer:ro \
#     -v /tmp/out:/out swaydesk-smoke:debian13 /repo/rust/scripts/headless-session-menu.sh [rust|python]
#
# O session-action é trocado por um falso, que grava a ação. Os casos: o menu sobe com a versão pedida;
# clicar fora fecha; abrir de novo fecha; clicar num botão fecha o menu e roda a ação, numa sessão
# própria; um CRITICAL do GTK derruba o menu (G_DEBUG). A confirmação (--confirm, a do sway-sessionmgr):
# Cancelar e clicar fora não agem; "Reiniciar agora" age; ela abre no lugar do menu e de outra confirmação,
# e o menu aberto sobre ela a cancela. Só no Rust, as ações do lançador: --confirm ... --wait (aberta depois de
# 63 s, sem agir; sair), e --run lock e suspend (bloqueia antes e não suspende se o bloqueio falhar; recusa as
# outras ações). O teclado (letras, setas, Esc) e o fim da contagem de 60 s ficam para a VM:
# o headless não tem teclado virtual. Sai com 1 se algum caso falhar.
set -u
. /repo/rust/scripts/lib-wait.sh
impl=${1:-rust}
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME/.local/bin" "$HOME/.config/swaydesk" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
for f in /repo/home/.local/bin/*; do ln -sf "$f" "$HOME/.local/bin/"; done
for f in /bin/swaydesk-*; do [ "${f##*/}" = swaydesk-vpointer ] || cp "$f" "$HOME/.local/bin/"; done
rm -f "$HOME/.local/bin/session-action"
cat > "$HOME/.local/bin/session-action" <<'SH'
#!/bin/sh
echo "$1 sid=$(ps -o sid= -p $$ | tr -d ' ')" >> /tmp/actions
SH
chmod +x "$HOME/.local/bin/session-action"

export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=1 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\n' > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
/bin/swaydesk-vpointer sleep 3600000 & keeper=$!
trap 'kill $keeper 2>/dev/null' EXIT
sleep 0.5

failed=0
ok() { printf 'ok      %s\n' "$1"; }
fail() { printf 'FALHOU  %s\n' "$1"; failed=1; }
pointer() { /bin/swaydesk-vpointer --size 1280x720 "$@"; }
shot() { grim "/out/session-menu-$impl-$1.png" 2>/dev/null; }
pidfile=$XDG_RUNTIME_DIR/session-menu.pid
menu() { env G_DEBUG=fatal-criticals SWAY_SESSION_MENU_IMPL=$impl "$HOME/.local/bin/session-menu" "$@" >> /tmp/menu.log 2>&1 & }
up() {  # espera o menu abrir e desenhar; devolve o PID
  wait_for test -e "$pidfile" || { echo "timeout: no $pidfile after $deadline s" >&2; return; }
  sleep 1
  cat "$pidfile" 2>/dev/null
}
dead() { ! kill -0 "$1" 2>/dev/null; }
gone() {  # o processo saiu em até $deadline s; senão, diz qual ficou
  wait_for dead "$1" && return 0
  printf '        (o PID %s continua vivo depois de %s s)\n' "$1" "$deadline"
  return 1
}
next_pid() {  # next_pid ANTIGO: o PID de outro menu vivo no arquivo, em até $deadline s
  local p n=$ticks
  while ((n-- > 0)); do
    p=$(cat "$pidfile" 2>/dev/null)
    [ -n "$p" ] && [ "$p" != "$1" ] && kill -0 "$p" 2>/dev/null && { echo "$p"; return; }
    sleep 0.1
  done
  echo "timeout: no menu other than $1 in $pidfile after $deadline s" >&2
}
has_action() { [ -s /tmp/actions ]; }

menu
pid=$(up)
if [ -z "$pid" ] || ! kill -0 "$pid" 2>/dev/null; then
  fail "o menu não subiu"; cat /tmp/menu.log; exit 1
fi
exe=$(readlink /proc/$pid/exe)
case "$impl:$exe" in rust:*swaydesk-session-menu|python:*python3*) ok "sobe ($exe, comm $(cat /proc/$pid/comm))" ;; *) fail "binário errado: $exe" ;; esac
shot 1-aberto
pointer move 60 60 sleep 100 click sleep 300
gone "$pid" && ok "clicar fora fecha" || { fail "clicar fora não fechou"; kill "$pid"; }

menu
pid=$(up)
# Um clique no cartão (no cabeçalho, fora dos botões) não fecha
pointer move 640 290 sleep 100 click sleep 500
kill -0 "$pid" 2>/dev/null && ok "clicar no cartão não fecha" || fail "clicar no cartão fechou"
"$HOME/.local/bin/session-menu" & wait $!
gone "$pid" && ok "abrir de novo fecha" || { fail "abrir de novo não fechou"; kill "$pid"; }
[ -e "$pidfile" ] && fail "o arquivo de PID ficou" || ok "apaga o arquivo de PID"

menu
pid=$(up)
# O terceiro botão (Suspender) fica no centro da tela; a fileira, abaixo do cabeçalho
pointer move 640 370 sleep 100 click sleep 300
gone "$pid" && ok "o botão fecha o menu" || { fail "o botão não fechou o menu"; kill "$pid"; }
wait_for has_action
action=$(cat /tmp/actions 2>/dev/null)
case $action in
  "suspend sid="*) [ "${action#*sid=}" != "$(ps -o sid= -p $$ | tr -d ' ')" ] && ok "roda a ação ($action)" || fail "a ação ficou na sessão do menu" ;;
  *) fail "a ação não rodou ou veio errada: '$action'" ;;
esac

# A confirmação: o cartão no centro, com Cancelar (à esquerda) e Reiniciar agora (à direita) na fileira
cancel_x=560 accept_x=730 row_y=371
no_action() { sleep 0.5; [ -s /tmp/actions ] && fail "$1: rodou '$(cat /tmp/actions)'" || ok "$1: não age"; }
: > /tmp/actions
menu --confirm reboot
pid=$(up)
[ -n "$pid" ] && grep -q -- "--confirm" /proc/$pid/cmdline && ok "a confirmação sobe" || fail "a confirmação não subiu"
shot 2-confirmar
pointer move $cancel_x $row_y sleep 100 click sleep 300
gone "$pid" && ok "Cancelar fecha" || { fail "Cancelar não fechou"; kill "$pid"; }
no_action "Cancelar"

menu --confirm reboot
pid=$(up)
pointer move 60 60 sleep 100 click sleep 300
gone "$pid" && ok "clicar fora fecha a confirmação" || { fail "clicar fora não fechou a confirmação"; kill "$pid"; }
no_action "clicar fora"

# Outra confirmação, o menu e de novo a confirmação: cada um abre no lugar do anterior, sem agir
menu --confirm reboot
pid=$(up)
menu --confirm poweroff
pid2=$(next_pid "$pid")
gone "$pid" && [ -n "$pid2" ] && ok "outra confirmação abre no lugar" || fail "outra confirmação não substituiu a aberta"
menu
pid3=$(next_pid "$pid2")
gone "$pid2" && [ -n "$pid3" ] && ! grep -q -- "--confirm" /proc/$pid3/cmdline && ok "o menu cancela a confirmação e abre" || fail "o menu não abriu no lugar da confirmação"
menu --confirm reboot
pid4=$(next_pid "$pid3")
gone "$pid3" && [ -n "$pid4" ] && ok "a confirmação abre no lugar do menu" || fail "a confirmação não abriu no lugar do menu"
sleep 1
no_action "trocas"
pointer move $accept_x $row_y sleep 100 click sleep 300
gone "$pid4" && ok "Reiniciar agora fecha" || { fail "Reiniciar agora não fechou"; kill "$pid4"; }
wait_for has_action
case $(cat /tmp/actions 2>/dev/null) in
  "reboot sid="*) ok "Reiniciar agora reinicia" ;;
  *) fail "Reiniciar agora: '$(cat /tmp/actions 2>/dev/null)'" ;;
esac
grep -q -- "--confirm takes" /tmp/menu.log && fail "pedido inválido no log"
"$HOME/.local/bin/session-menu" --confirm suspend 2>/dev/null; [ $? -eq 2 ] && ok "--confirm suspend sai com 2" || fail "--confirm suspend não saiu com 2"

if [ "$impl" = rust ]; then
  bin=$HOME/.local/bin/swaydesk-session-menu
  actions() { sed 's/ sid=.*//' /tmp/actions 2>/dev/null | tr '\n' ' '; }
  : > /tmp/actions
  # A do lançador (--wait) não tem contagem: passados os 60 s, segue aberta e nada rodou
  : > /tmp/actions
  menu --confirm reboot --wait
  pid=$(up)
  sleep 63
  [ -n "$pid" ] && [ -d "/proc/$pid" ] && ok "com --wait, segue aberta depois de 60 s" || fail "com --wait, a confirmação sumiu"
  shot 3-confirmar-espera
  no_action "--wait depois de 60 s"
  pointer move $cancel_x $row_y sleep 100 click sleep 300
  gone "$pid" && ok "Cancelar a que espera fecha" || { fail "Cancelar não fechou a que espera"; kill "$pid"; }
  : > /tmp/actions
  menu --confirm logout --wait
  pid=$(up)
  [ -n "$pid" ] && ok "a confirmação de sair sobe" || fail "a confirmação de sair não subiu"
  shot 4-confirmar-sair
  pointer move $cancel_x $row_y sleep 100 click sleep 300
  gone "$pid" && ok "Cancelar o sair fecha" || { fail "Cancelar o sair não fechou"; kill "$pid"; }
  no_action "Cancelar o sair"
  menu --confirm logout --wait
  pid=$(up)
  pointer move $accept_x $row_y sleep 100 click sleep 300
  gone "$pid" && ok "Sair agora fecha" || { fail "Sair agora não fechou"; kill "$pid"; }
  wait_for has_action
  [ "$(actions)" = "logout " ] && ok "Sair agora sai" || fail "Sair agora: '$(actions)'"

  : > /tmp/actions
  "$bin" --run lock; sleep 1
  [ "$(actions)" = "lock " ] && ok "--run lock bloqueia" || fail "--run lock: '$(actions)'"
  : > /tmp/actions
  "$bin" --run suspend; sleep 1
  [ "$(actions)" = "lock suspend " ] && ok "--run suspend bloqueia antes" || fail "--run suspend: '$(actions)'"
  # O bloqueio falha: não suspende
  cat > "$HOME/.local/bin/session-action" <<'SH'
#!/bin/sh
echo "$1 sid=0" >> /tmp/actions
[ "$1" != lock ]
SH
  : > /tmp/actions
  "$bin" --run suspend; sleep 1
  [ "$(actions)" = "lock " ] && ok "sem bloqueio, não suspende" || fail "suspendeu sem bloqueio: '$(actions)'"
  : > /tmp/actions
  for action in poweroff reboot logout; do
    "$bin" --run "$action" 2>/dev/null; [ $? -eq 2 ] && ok "--run $action sai com 2" || fail "--run $action não saiu com 2"
  done
  no_action "--run recusado"

  # A segunda barreira: só recusa quem vê OUTRO session-menu vivo no arquivo de PID. Sem ninguém nomeado (arquivo
  # perdido, vazio ou que não pôde ser gravado), o clique age. Bloquear nunca é barrado. Toda recusa avisa
  mkdir -p /tmp/fake
  printf '#!/bin/sh\necho "$*" >> /tmp/notices\n' > /tmp/fake/notify-send
  chmod +x /tmp/fake/notify-send
  export PATH=/tmp/fake:$PATH
  log_file=$XDG_RUNTIME_DIR/waybar-popups.log
  refused() { grep -c "não é mais o atual" "$log_file" 2>/dev/null; }
  lock_x=405
  two() {  # two ARGS...: uma segunda instância de verdade (other) e, por cima, a que o teste clica (pid)
    rm -f "$pidfile"; menu --confirm reboot --wait; other=$(up)
    rm -f "$pidfile"; menu "$@"; pid=$(up)
  }
  drop_other() { kill "$other" 2>/dev/null; gone "$other" || kill -9 "$other"; rm -f "$pidfile"; }
  refusal() {  # refusal NOME ANTES: fechou sem agir, pela recusa e avisando
    [ -n "$pid" ] && gone "$pid" && ok "$1 fecha" || { fail "$1 não fechou"; kill "$pid"; }
    no_action "$1"
    [ "$(refused)" -gt "${2:-0}" ] && ok "$1: recusada" || fail "$1: fechou por outro motivo"
    [ -s /tmp/notices ] && ok "$1: avisa" || fail "$1: sem aviso"
  }
  orphan() {  # orphan NOME BOTÃO_X ARGS...: o arquivo nomeia outro vivo, e o clique
    local name=$1 x=$2; shift 2
    two "$@"
    : > /tmp/actions; : > /tmp/notices
    before=$(refused)
    echo "$other" > "$pidfile"
    pointer move "$x" $row_y sleep 100 click sleep 300
    refusal "$name com outro nomeado" "$before"
    drop_other
  }
  orphan "confirmação de desligar" $accept_x --confirm poweroff --wait
  orphan "confirmação de reiniciar" $accept_x --confirm reboot --wait
  orphan "confirmação de sair" $accept_x --confirm logout --wait
  row_y=370 orphan "menu (suspender)" 640

  # Bloquear age mesmo com outro nomeado
  two
  : > /tmp/actions
  echo "$other" > "$pidfile"
  pointer move $lock_x 370 sleep 100 click sleep 300
  wait_for has_action
  [ "$(actions)" = "lock " ] && ok "bloquear nunca é barrado" || fail "bloquear barrado: '$(actions)'"
  drop_other

  # A contagem de quem vê outro nomeado não age
  two --confirm poweroff
  : > /tmp/actions; : > /tmp/notices
  before=$(refused)
  echo "$other" > "$pidfile"
  sleep 62
  refusal "contagem com outro nomeado" "$before"
  drop_other

  # Sem teclado no assento (como aqui), o foco não diz se a tela está bloqueada: com um bloqueio no ar (o supervisor
  # do sway-lock), a contagem não anda; desbloqueada, recomeça.
  # O falso tem o nome de processo do bloqueio do Debian 13 (o supervisor, um script do env bash, aparece como bash)
  printf '#!/usr/bin/python3\nimport time\ntime.sleep(300)\n' > /tmp/fake/sway-lock-gtk; chmod +x /tmp/fake/sway-lock-gtk
  : > /tmp/actions
  /tmp/fake/sway-lock-gtk & lock=$!
  menu --confirm poweroff; pid=$(up)
  sleep 65
  no_action "sem teclado e bloqueada, a contagem"
  kill "$lock"; wait "$lock" 2>/dev/null
  ticks=900 wait_for has_action
  ticks=$((deadline * 10))
  [ "$(actions)" = "poweroff " ] && ok "desbloqueada, a contagem age" || fail "desbloqueada: '$(actions)'"
  gone "$pid" || kill "$pid"
  rm -f "$pidfile"

  # Outro está abrindo (tem a trava) e ainda não gravou o PID dele: quem sai espera a gravação
  two --confirm poweroff --wait
  : > /tmp/actions; : > /tmp/notices
  before=$(refused)
  exec 9>"$XDG_RUNTIME_DIR/session-menu.lock"; flock 9
  pointer move $accept_x $row_y sleep 100 click sleep 300
  echo "$other" > "$pidfile"
  exec 9>&-
  refusal "durante a troca" "$before"
  drop_other

  # Quem sai não mexe no arquivo enquanto outro tem a trava: era o defeito (o apagava depois de o novo gravar)
  two
  exec 9>"$XDG_RUNTIME_DIR/session-menu.lock"; flock 9
  kill "$pid"; sleep 1
  [ -e "$pidfile" ] && ok "saindo com a trava tomada, o arquivo fica" || fail "apagou o arquivo com a trava tomada"
  echo "$other" > "$pidfile"
  exec 9>&-
  gone "$pid" && [ "$(cat "$pidfile" 2>/dev/null)" = "$other" ] && ok "o arquivo do novo fica" || fail "o arquivo do novo sumiu"
  drop_other

  # Ninguém nomeado: o clique e a contagem agem
  nobody() {  # nobody NOME AÇÃO COMANDO_NO_ARQUIVO BOTÃO_X ARGS...
    local name=$1 want=$2 spoil=$3 x=$4; shift 4
    rm -f "$pidfile"
    menu "$@"; pid=$(up)
    : > /tmp/actions
    eval "$spoil"
    [ -z "$x" ] || pointer move "$x" $row_y sleep 100 click sleep 300
    wait_for has_action
    [ "$(actions)" = "$want " ] && ok "$name age" || fail "$name: '$(actions)'"
    gone "$pid" || { fail "$name não fechou"; kill "$pid"; }
    rm -f "$pidfile"
  }
  nobody "sem arquivo de PID, o clique" poweroff 'rm -f "$pidfile"' $accept_x --confirm poweroff --wait
  nobody "com o arquivo de PID vazio, o clique" reboot ': > "$pidfile"' $accept_x --confirm reboot --wait
  ticks=700 nobody "sem arquivo de PID, a contagem" poweroff 'rm -f "$pidfile"' "" --confirm poweroff
  ticks=$((deadline * 10))

  # O arquivo de PID não pôde ser gravado (disco cheio; aqui, uma pasta no lugar)
  mkdir "$pidfile"
  : > /tmp/actions
  menu --confirm poweroff --wait
  sleep 3
  pointer move $accept_x $row_y sleep 100 click sleep 300
  wait_for has_action
  [ "$(actions)" = "poweroff " ] && ok "sem arquivo de PID gravável, o clique age" || fail "sem arquivo de PID gravável: '$(actions)'"
  rmdir "$pidfile"
fi

grep -q "CRITICAL\|Traceback" /tmp/menu.log && { fail "avisos no log"; cat /tmp/menu.log; }
exit $failed
