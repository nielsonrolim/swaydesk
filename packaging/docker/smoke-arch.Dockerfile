# swaydesk-smoke:arch: a headless Sway on Arch, for the tests that must also see Arch's newer GTK 4
# (rust/scripts/headless-contrast.sh and headless-light-mode.sh, which the battery runs; headless-topbar.sh and
# headless-output-gone.sh, run by hand). The same tools as the Debian smoke image, as far as those tests call them; swaybg (a dependency of Debian's sway, only optional on Arch)
# for the background that headless-topbar.sh and headless-output-gone.sh measure against. See README.md.
FROM archlinux:latest
RUN pacman -Syu --noconfirm --needed sway grim wtype python python-gobject gtk4 gtk4-layer-shell gtk3 gtk-layer-shell \
    glib2 gsettings-desktop-schemas adwaita-icon-theme noto-fonts dbus mesa librsvg diffutils swaybg procps-ng systemd && pacman -Scc --noconfirm
# O sway do Arch vem com cap_sys_nice no arquivo, que o contêiner não dá a quem não é root: sem tirar, ele nem roda
RUN setcap -r /usr/bin/sway
CMD ["/usr/bin/bash"]
