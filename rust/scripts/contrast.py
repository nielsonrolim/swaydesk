#!/usr/bin/env python3
"""O contraste do texto e dos ícones simbólicos numa captura de tela (PPM): contrast.py NORMAL SEM_TEXTO.

SEM_TEXTO é a mesma tela com o texto transparente (um gtk.css do usuário). Os pixels que diferem são os do texto; cada
letra ou ícone é um grupo de pixels vizinhos, e o contraste dele (o do WCAG) é o maior entre um pixel dele e o fundo
que aparece sem o texto. Imprime, numa linha: quantos grupos há, o 2º percentil e o menor contraste deles, quantos
ficam abaixo de 2, e onde está o pior."""

import re
import sys

NOISE = 8  # diferença de um canal que não conta
SMALL = 6  # grupos com menos pixels são sobra de antisserrilhado


def ppm(path):
    data = open(path, "rb").read()
    header = re.match(rb"P6\s+(\d+)\s+(\d+)\s+(\d+)\s", data)
    return int(header[1]), int(header[2]), data[header.end():]


def channel(value):
    value /= 255
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


LINEAR = [channel(v) for v in range(256)]


def luminance(pixels, i):
    return 0.2126 * LINEAR[pixels[i]] + 0.7152 * LINEAR[pixels[i + 1]] + 0.0722 * LINEAR[pixels[i + 2]]


def ratio(a, b):
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


def measure(normal_path, blank_path):
    width, height, normal = ppm(normal_path)
    _, _, blank = ppm(blank_path)
    ink = {}
    row = width * 3
    for y in range(height):
        start = y * row
        if normal[start:start + row] == blank[start:start + row]:
            continue
        for x in range(width):
            i = start + x * 3
            if any(abs(normal[i + c] - blank[i + c]) > NOISE for c in range(3)):
                ink[(x, y)] = ratio(luminance(normal, i), luminance(blank, i))
    groups = []
    while ink:
        point, best = ink.popitem()
        pending, size = [point], 1
        while pending:
            x, y = pending.pop()
            for near in ((x + dx, y + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)):
                value = ink.pop(near, None)
                if value is not None:
                    best, size = max(best, value), size + 1
                    pending.append(near)
        if size >= SMALL:
            groups.append((best, point))
    return sorted(groups)


if __name__ == "__main__":
    groups = measure(sys.argv[1], sys.argv[2])
    if not groups:
        print("0 0 0 0 -")
    else:
        worst, (x, y) = groups[0]
        low = groups[len(groups) // 50][0]
        print(len(groups), f"{low:.2f}", f"{worst:.2f}", sum(1 for value, _ in groups if value < 2), f"{x},{y}")
