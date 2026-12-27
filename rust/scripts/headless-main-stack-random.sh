#!/bin/bash
# Rodada curta: o contêiner sai (--rm) ao fim do teste, e nada dele fica no ar.
# O swaydesk-main-stack com gestos sorteados em volta de cada lote, dentro do swaydesk-smoke:debian13:
#   docker run --rm -v <repo>:/repo:ro -v <bin>/swaydesk-main-stack:/bin/swaydesk-main-stack:ro \
#     swaydesk-smoke:debian13 /repo/rust/scripts/headless-main-stack-random.sh [SEMENTE [RODADAS [LINHA DO CONFIG]]]
# Antes das sorteadas, as que já falharam uma vez. A linha vai para o config do Sway (`workspace_layout tabbed`).
# Cada rodada monta uma área de 2 a 5 janelas (pilha normal, em abas ou empilhada, às vezes com uma flutuante, o foco em
# qualquer lugar), provoca um lote e faz um ou dois gestos logo antes ou logo depois dele. Depois, a janela mexida tem de estar
# onde o gesto a pôs, as outras arrumadas na ordem (depois de um `move` numa direção, em qualquer uma), o foco onde o gesto o deixou, a ordem de uso levando a ele, e a próxima janela na principal. A mesma
# semente sorteia as mesmas rodadas. Sai com 1 se algo falhar, e diz quantos lotes cada rodada custou.
set -u
. /repo/rust/scripts/lib-wait.sh
export HOME=/tmp/home XDG_RUNTIME_DIR=/tmp/xdg
mkdir -p "$HOME" && mkdir -p -m 700 "$XDG_RUNTIME_DIR"
export WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_HEADLESS_OUTPUTS=2 LANG=C.UTF-8
printf 'output HEADLESS-1 resolution 1280x720\noutput HEADLESS-2 resolution 1280x720\n%s\n' "${3:-}" > /tmp/sway.conf
sway -c /tmp/sway.conf > /tmp/sway.log 2>&1 &
wait_sway
export WAYLAND_DISPLAY=wayland-1 SWAYSOCK=$(ls $XDG_RUNTIME_DIR/sway-ipc.*.sock)
# As janelas todas num processo só, que abre uma por linha recebida
mkfifo /tmp/open
cat > /tmp/windows.py <<'PY'
import threading
import gi
try:
    gi.require_version("Gtk", "3.0")
except ValueError:
    gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk
kept = {}
def show(name):
    kept[name] = window = Gtk.Window(title=name)
    window.show_all() if Gtk.get_major_version() == 3 else window.present()
def read():
    while True:
        for line in open("/tmp/open"):
            GLib.idle_add(show, line.strip())
Gtk.init() if Gtk.get_major_version() == 4 else None
threading.Thread(target=read, daemon=True).start()
GLib.MainLoop().run()
PY
python3 /tmp/windows.py 2> /tmp/windows.log &
cat > /tmp/random_rounds.py <<'PY'
import json, os, random, socket, struct, subprocess, sys, threading, time
REAL, FAKE = os.environ["SWAYSOCK"], "/tmp/fake.sock"

def message(sock):
    def read(n):
        data = b""
        while len(data) < n:
            part = sock.recv(n - len(data))
            if not part:
                raise EOFError
            data += part
        return data
    header = read(14)
    size, kind = struct.unpack("=II", header[6:])
    return header, kind, read(size)

class Sway:
    def __init__(self):
        self.sock, self.lock = socket.socket(socket.AF_UNIX), threading.Lock()
        self.sock.connect(REAL)
    def ask(self, kind, text=""):
        with self.lock:
            data = text.encode()
            self.sock.sendall(b"i3-ipc" + struct.pack("=II", len(data), kind) + data)
            return json.loads(message(self.sock)[2].decode("utf-8", "replace"))
sway = Sway()
def run(command): return sway.ask(0, command)

# O intermediário: conta os lotes e faz o gesto seguinte da fila logo antes, ou logo depois, do lote
queue, batches, answered = [], [], threading.Event()
def pump(source, target, commands, state):
    try:
        while True:
            header, kind, payload = message(source)
            if commands and kind == 0:
                batches.append(payload)
                if b"__main_stack" in payload and queue and not state:
                    when, gesture = queue.pop(0)
                    if when == "before":
                        gesture()
                    else:
                        state.append(gesture)
            target.sendall(header + payload)
            if not commands and kind == 0 and state:
                state.pop()()
    except (EOFError, OSError):
        for sock in (source, target):
            try: sock.shutdown(socket.SHUT_RDWR)
            except OSError: pass
server = socket.socket(socket.AF_UNIX)
server.bind(FAKE)
server.listen()
def serve():
    while True:
        ours, _ = server.accept()
        real, state = socket.socket(socket.AF_UNIX), []
        real.connect(REAL)
        threading.Thread(target=pump, args=(ours, real, True, state), daemon=True).start()
        threading.Thread(target=pump, args=(real, ours, False, state), daemon=True).start()
threading.Thread(target=serve, daemon=True).start()
component = subprocess.Popen(["swaydesk-main-stack"], env=dict(os.environ, SWAYSOCK=FAKE))
fifo = open("/tmp/open", "w")

def leaves(node):
    if node["nodes"]: return [name for child in node["nodes"] for name in leaves(child)]
    return [] if node["type"] == "workspace" else [node["name"]]
class Look:
    """Uma leitura: as áreas, onde está cada janela e o foco"""
    def __init__(self):
        self.areas, self.place, self.focus = {}, {}, None
        root = sway.ask(4)
        # Aonde leva a ordem de uso (as listas `focus`), que as áreas por monitor, os popups e o lançador leem
        node = root
        while node:
            self.used = node["name"]
            node = next((c for c in node["nodes"] + node["floating_nodes"] if c["id"] in node["focus"][:1]), None)
        for output in root["nodes"]:
            for area in output["nodes"]:
                self.areas[area["name"]] = area
                self.place.update({name: (area["name"], "tiled") for name in leaves(area)})
                for floating in area["floating_nodes"]:
                    self.place.update({name: (area["name"], "floating") for name in leaves(floating)})
                self.walk(area, area["name"])
    def walk(self, node, area):
        if node["focused"]: self.focus = (area, None if node["type"] == "workspace" else node["name"])
        for child in node["nodes"] + node["floating_nodes"]: self.walk(child, area)
    def shape(self, name):
        def text(n): return n["name"] if not n["nodes"] else n["layout"] + "(" + " ".join(map(text, n["nodes"])) + ")"
        area = self.areas.get(name)
        return text(area) if area and area["nodes"] else ""
    def arranged(self, name):
        """A ordem e o layout da pilha; None se a área não está arrumada"""
        area = self.areas.get(name)
        found = leaves(area) if area else []
        if len(found) < 2: return found, None
        nodes, layout = area["nodes"], area["layout"]
        if len(nodes) == 1 and layout == "splitv" and nodes[0]["layout"] == "splith": nodes, layout = nodes[0]["nodes"], "splith"
        if layout != "splith" or len(nodes) != 2 or len(leaves(nodes[0])) != 1: return None
        if not nodes[1]["nodes"] or any(child["nodes"] for child in nodes[1]["nodes"]): return None
        return found, nodes[1]["layout"]
def wait(check, seconds=3.0):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if check(): return True
        time.sleep(0.03)
    return bool(check())
def show(name):
    fifo.write(name + "\n")
    fifo.flush()
    wait(lambda: name in Look().place, 10)
def quoted(name): return "'" + name + "'" if '"' in name else '"' + name + '"'

failed, limits = {}, []
def bad(kind, case, text):
    failed[kind] = failed.get(kind, 0) + 1
    print("FALHOU ", kind, json.dumps(case, ensure_ascii=False), text, flush=True)
def clean():
    run('[title="^(W[0-9]|[NMPF])$"] kill')
    wait(lambda: set(Look().place) == {"Z"}, 10)
    time.sleep(0.35)

AWAY = {"sent": ("move --no-auto-back-and-forth container to workspace 2", ("2", "tiled")), "followed": ("move --no-auto-back-and-forth container to workspace 3, workspace --no-auto-back-and-forth 3", ("3", "tiled")),
        "followed over": ("move --no-auto-back-and-forth container to workspace 2, workspace --no-auto-back-and-forth 2", ("2", "tiled")), "scratchpad": ("move scratchpad", ("__i3_scratch", "floating")),
        "floating": ("floating enable", None), "closed": ("kill", None)}
KEYS = ["move left", "move right", "move up", "move down"]
def round_of(case):
    area, count, stack = case["area"], case["count"], case["stack"]
    run("focus output HEADLESS-1; workspace --no-auto-back-and-forth " + quoted(area))
    if case["floating"]:
        show("F")
        run('[title="^F$"] floating enable')
    order = []
    for i in range(1, count + 1):
        show(f"W{i}")
        order.insert(0, f"W{i}")
        if not wait(lambda: (Look().arranged(area) or [None])[0] == order):
            return bad("começo", case, Look().shape(area))
        time.sleep(0.05)
    if stack != "splitv" and count > 2:
        run(f'[title="^W1$"] layout {stack}')
        time.sleep(0.56)
    focus = case["focus"]
    run("focus output HEADLESS-2" if focus == "other" else '[title="^F$"] focus' if focus == "F" else f'[title="^{order[focus]}$"] focus')
    time.sleep(0.1)
    left, wanted, seen, loose = list(order), {}, {}, []
    if case["cause"] == "open": left.insert(0, "N")
    names = list(left)
    def gesture(at, what):
        def do():
            if what == "another":
                show("M")
                if Look().place["M"] == (area, "tiled"): left.insert(0, "M")
            elif what == "workspace": run("workspace --no-auto-back-and-forth 3")
            else:
                # Como a tecla, na janela em uso; ou numa escolhida
                now = Look().focus
                name = now[1] if at is None else names[at]
                if name not in left or at is None and now[0] != area: return
                if what in KEYS:
                    run(("" if at is None else f'[title="^{name}$"] ') + what)
                    loose.append(what)
                    # Da ponta, a janela vai ao outro monitor
                    place = Look().place[name]
                    if place[0] != area:
                        left.remove(name)
                        wanted[name] = place
                    seen["focus"] = Look().focus
                    return
                command, place = AWAY[what]
                run(("" if at is None else f'[title="^{name}$"] focus; ' if "followed" in what else f'[title="^{name}$"] ') + command)
                left.remove(name)
                wanted[name] = (area, "floating") if what == "floating" else place
                if what == "closed": wait(lambda: name not in Look().place)
            seen["focus"] = Look().focus
        return do
    # Com o foco no outro monitor, a nova abre lá e é trazida
    away = case["cause"] == "open" and focus == "other"
    if away:
        show("N")
        time.sleep(0.6)
    batches.clear()
    queue[:] = [(when, gesture(at, what)) for when, at, what in case["gestures"]]
    if case["together"] and len(queue) == 2:
        (when, one), (_, two) = queue
        queue[:] = [(when, lambda: (one(), two()))]
    if away: run('[title="^N$"] move --no-auto-back-and-forth container to workspace ' + quoted(area))
    elif case["cause"] == "open": show("N")
    elif case["cause"] == "sent":
        run(f'[title="^{order[0]}$"] focus')
        time.sleep(0.1)
        left.pop(0)
        run("move --no-auto-back-and-forth container to workspace 2")
    elif case["cause"] == "down": run(f'[title="^{order[0]}$"] move down')
    else:
        left.pop(0)
        run(f'[title="^{order[0]}$"] kill')
    wait(lambda: not queue, 1.2)
    queue.clear()
    time.sleep(0.6)
    cost = len(batches)
    look = Look()
    # O foco que o gesto deixou num contêiner ou na própria área pode acabar numa janela dela
    kept = seen.get("focus", look.focus)
    # Um limite conhecido: uma tecla `move` e a saída de uma janela, as duas antes do lote. A tecla muda qual o Sway escolheria
    # depois, e a leitura é de antes dela: o foco pode ficar noutra janela da área. O resto se confere
    whats = [what for when, _, what in case["gestures"] if when == "before"]
    vague = len(whats) == 2 and whats[0] in KEYS and whats[1] in AWAY and look.focus and kept and look.focus[0] == kept[0]
    if vague and look.focus != kept: limits.append(case)
    elif look.focus != kept and not (kept and kept[1] is None and look.focus and look.focus[0] == kept[0]): bad("foco", case, f"era {seen['focus']}, ficou {look.focus}")
    if look.focus and look.focus[1] and look.used != look.focus[1]: bad("ordem de uso", case, f"leva a {look.used}, e o foco está em {look.focus}; {look.shape(area)}")
    run("focus output HEADLESS-1; workspace --no-auto-back-and-forth " + quoted(area))
    def right():
        look = Look()
        got = look.arranged(area)
        layout = {"stacking": "stacked"}.get(stack, stack)
        return ("__main_stack" not in look.areas and all(look.place.get(n) == p for n, p in wanted.items()) and got is not None and (got[0] == left or bool(loose) and sorted(got[0]) == sorted(left))
                and (count < 3 or len(left) < 3 or got[1] == layout))
    fine = wait(right, 2.5)
    if not fine:
        look = Look()
        moved = {n: look.place.get(n) for n, p in wanted.items() if look.place.get(n) != p}
        bad("janela trazida de volta" if moved else "arrumação", case, f"{look.shape(area)}, esperado {left} {moved or ''}")
    show("P")
    left.insert(0, "P")
    if not wait(lambda: right() and Look().arranged(area)[0][0] == "P", 2.5) and (fine or Look().arranged(area) is None): bad("parada", case, f"{Look().shape(area)}, esperado {left}")
    return cost

NAMES = ["1"] * 8 + ["13:3", "★", "a.b*", "(x)", "2+2|$", " x y ", "a;b,c", "café", "^", "[a]", "a\\b", "it's", 'say "hi"']
def draw(rnd):
    count, cause = rnd.randint(2, 5), rnd.choice(["open", "open", "sent", "closed", "down"])
    floating = rnd.random() < 0.3
    focus = rnd.choice([rnd.randrange(count)] * 4 + ["other"] + (["F"] if floating else []))
    total = count + 1 if cause == "open" else count
    first = 1 if cause in ("sent", "closed") else 0
    places = rnd.sample(range(first, total), min(2, total - first))
    gestures = [(rnd.choice(["before"] * 3 + ["after"]), rnd.choice([at, at, None]), rnd.choice([*AWAY, *AWAY, *KEYS, *KEYS, "another", "workspace"])) for at in places]
    # O scratchpad só com a janela em uso, como a tecla: por critério, o Sway muda o foco de janela
    gestures = [(when, None if what == "scratchpad" else at, what) for when, at, what in gestures]
    if rnd.random() < 0.5 or [g[2] for g in gestures].count("another") > 1: gestures = gestures[:1]
    return dict(area=rnd.choice(NAMES), count=count, stack=rnd.choice(["splitv", "tabbed", "stacking"]), floating=floating, focus=focus,
                cause=cause, gestures=gestures, together=rnd.random() < 0.6)
def fixed(count, stack, focus, cause, *gestures, floating=False, together=True, area="1"):
    return dict(area=area, count=count, stack=stack, floating=floating, focus=focus, cause=cause, gestures=list(gestures), together=together)
# Os que já falharam: a principal sai e, logo depois, a da pilha que ficou com o foco; a nova sai com uma flutuante na área;
# duas abrem juntas; nomes de área com sinais; a janela do meio sai de uma pilha em abas; o usuário vai para uma área vazia; a em uso
# sai da pilha, e o foco fica nela; a primeira leitura depois do lote é com a área escondida; uma tecla põe a em uso mais fundo antes do lote, ou logo depois dele; a
# flutuante em uso sai
FIXED = [fixed(5, "splitv", 3, "sent", ("before", None, "sent")), fixed(5, "tabbed", 4, "closed", ("before", 4, "floating")),
         fixed(4, "stacking", 3, "closed", ("before", None, "followed")), fixed(3, "splitv", 0, "open", ("before", 0, "closed"), floating=True),
         fixed(3, "tabbed", 0, "open", ("before", 0, "sent"), ("before", 1, "sent"), floating=True), fixed(4, "stacking", 3, "open", ("before", 2, "another")),
         fixed(4, "tabbed", 0, "open", ("before", 2, "sent"), ("before", 3, "closed"), together=False), fixed(3, "splitv", 0, "open", ("before", 2, "sent"), area="^"),
         fixed(3, "tabbed", 1, "open", ("before", 0, "followed")), fixed(5, "tabbed", 0, "open", ("before", 3, "sent"), area="[a]"),
         fixed(5, "tabbed", 1, "sent", ("before", None, "workspace")), fixed(4, "stacking", 1, "down", ("before", 1, "sent")),
         fixed(3, "stacking", 0, "sent", ("before", 1, "followed over")), fixed(3, "stacking", 1, "sent", ("before", None, "followed"), ("before", None, "sent")),
         fixed(4, "tabbed", 0, "closed", ("before", None, "another"), ("before", 3, "followed over"), area="★"),
         fixed(2, "tabbed", 0, "open", ("before", None, "move right")), fixed(3, "tabbed", 0, "down", ("before", None, "move up")),
         fixed(3, "stacking", 0, "open", ("after", None, "move down")), fixed(3, "splitv", "F", "closed", ("before", None, "sent"), floating=True),
         # Sem gesto nenhum: a ordem de uso, com a janela em uso em cada lugar da pilha
         *(fixed(4, stack, focus, cause, floating=floating) for stack in ("splitv", "tabbed") for focus in (1, 2, 3) for cause in ("open", "closed", "down") for floating in (False, True))]
run("focus output HEADLESS-2; workspace 2")
show("Z")
run("focus output HEADLESS-1; workspace 1")
time.sleep(0.5)
if sys.argv[1] == "case":
    cases = json.loads(sys.argv[2])
else:
    rnd = random.Random(int(sys.argv[1]))
    cases = FIXED + [draw(rnd) for _ in range(int(sys.argv[2]))]
costs = []
for case in cases:
    cost = round_of(case)
    if cost is not None: costs.append(cost)
    if len(cases) < 10: print("rodada ", json.dumps(case, ensure_ascii=False), cost, "lotes", flush=True)
    clean()
dead = component.poll()
if dead is not None: bad("o componente saiu", dead, "")
print(f"{len(costs)} rodadas, lotes por rodada: média {sum(costs) / max(len(costs), 1):.2f}, máximo {max(costs, default=0)}; falhas: {failed or 'nenhuma'}; no limite conhecido do foco: {len(limits)}", flush=True)
os._exit(1 if failed or not costs else 0)
PY
python3 /tmp/random_rounds.py "${1:-1}" "${2:-40}"
result=$?
swaymsg exit 2> /dev/null
exit $result
