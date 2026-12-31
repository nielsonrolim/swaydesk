# swaydesk-smoke:arch: a headless Sway on Arch, for the tests that must also see Arch's newer GTK 4
# (rust/scripts/headless-contrast.sh, which GTK 4.24 draws differently from Debian 13's 4.18). The same tools as the
# Debian smoke image, as far as that test calls them. See README.md.
FROM archlinux:latest
RUN pacman -Syu --noconfirm --needed sway grim wtype python python-gobject gtk4 gtk4-layer-shell gtk3 gtk-layer-shell \
    glib2 gsettings-desktop-schemas adwaita-icon-theme noto-fonts dbus mesa librsvg diffutils && pacman -Scc --noconfirm
# O sway do Arch vem com cap_sys_nice no arquivo, que o contêiner não dá a quem não é root: sem tirar, ele nem roda
RUN setcap -r /usr/bin/sway
CMD ["/usr/bin/bash"]
