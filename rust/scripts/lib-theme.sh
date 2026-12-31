#!/bin/bash
# Os temas GTK de mentira dos testes do visual, em $HOME/.themes (contraste, bloqueio e login).

theme_dir() {  # nome, fundo
  mkdir -p "$HOME/.themes/$1/gtk-3.0" "$HOME/.themes/$1/gtk-4.0"
  printf '@define-color theme_bg_color %s;\n' "$2" > "$HOME/.themes/$1/gtk-3.0/gtk.css"
}
classic() {  # nome, fundo, texto, seleção, desligado
  theme_dir "$1" "$2"
  cat > "$HOME/.themes/$1/gtk-4.0/gtk.css" <<CSS
* { color: $3; }
window, .background { background-color: $2; }
selection, *:selected { color: $3; background-color: $4; }
*:disabled { color: $5; }
CSS
  # Também como variante escura: no GTK 4.18, o prefer-dark sem um gtk-dark.css cai no tema embutido; no 4.24, lê o
  # gtk.css claro assim mesmo (o que o usuário viu com o Mint-Y)
  cp "$HOME/.themes/$1/gtk-4.0/gtk.css" "$HOME/.themes/$1/gtk-4.0/gtk-dark.css"
}

# A conta do teste com um tema GTK claro de terceiros, como o Mint-Y, que ainda contorna de magenta todo widget: onde
# o magenta aparece, o tema chegou à tela (o CSS da própria tela fixa as cores dos textos e esconderia o resto)
session_light_marked() {
  classic Marked '#f0f0f0' '#3b3b3b' '#ffd9b0' '#a0a0a0'
  for css in "$HOME"/.themes/Marked/gtk-4.0/*.css; do printf '* { outline: 2px solid #ff00ff; }\n' >> "$css"; done
  mkdir -p "$HOME/.config/gtk-4.0"
  printf '[Settings]\ngtk-theme-name=Marked\n' > "$HOME/.config/gtk-4.0/settings.ini"
  export GSETTINGS_BACKEND=keyfile  # onde há o gsettings, ele vale mais que o settings.ini
  ! command -v gsettings >/dev/null || gsettings set org.gnome.desktop.interface gtk-theme Marked
}
# Se a captura PPM $1 não tem o magenta da marca
unmarked_screen() {
  python3 -c '
import sys
d = open(sys.argv[1], "rb").read().split(b"\n", 3)[3]  # o cabeçalho do grim: P6, o tamanho e o 255
sys.exit(1 if any(d[i] > 200 and d[i + 1] < 80 and d[i + 2] > 200 for i in range(0, len(d), 3)) else 0)' "$1"
}
