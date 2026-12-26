# shellcheck shell=bash
# A área de um botão na tela, pelo fundo que ele ganha sob o ponteiro. Uso: hover_box X_FORA Y_FORA X Y — tira um
# print com o ponteiro em (X_FORA, Y_FORA), outro com ele em (X, Y), e diz "x y largura altura" do que mudou.
# O print traz o desenho do ponteiro: o retângulo dele nas duas posições não conta, e por isso (X, Y) tem de ficar
# para dentro do botão, com sobra em cima e à esquerda.
hover_box() {
  /bin/swaydesk-vpointer --size 1280x720 move "$1" "$2" sleep 100; sleep 0.8
  grim -t ppm /tmp/hover-off.ppm
  /bin/swaydesk-vpointer --size 1280x720 move "$3" "$4" sleep 100; sleep 0.8
  grim -t ppm /tmp/hover-on.ppm
  python3 - "$@" <<'PY'
import re
import sys
x0, y0, x1, y1 = (int(v) for v in sys.argv[1:5])
def pixels(path):
    data = open(path, "rb").read()
    m = re.match(rb"P6\s+(\d+)\s+(\d+)\s+(\d+)\s", data)
    return int(m[1]), int(m[2]), data[m.end():]
w, h, a = pixels("/tmp/hover-off.ppm")
b = pixels("/tmp/hover-on.ppm")[2]
def cursor(x, y):
    return any(px - 2 <= x < px + 20 and py - 2 <= y < py + 26 for px, py in ((x0, y0), (x1, y1)))
changed = [(x, y) for y in range(h) if a[y * w * 3:(y + 1) * w * 3] != b[y * w * 3:(y + 1) * w * 3]
           for x in range(w) if a[(y * w + x) * 3:(y * w + x) * 3 + 3] != b[(y * w + x) * 3:(y * w + x) * 3 + 3]
           and not cursor(x, y)]
if changed:
    xs, ys = [p[0] for p in changed], [p[1] for p in changed]
    print(min(xs), min(ys), max(xs) - min(xs) + 1, max(ys) - min(ys) + 1)
else:
    print(0, 0, 0, 0)
PY
}
