# swaydesk-smoke:debian13-rofi: the smoke image plus Debian 13's rofi (1.7, an X program) and Xwayland, for the launcher
# opened over our popups (rust/scripts/headless-launcher.sh). Apart from the smoke image, so the other headless tests
# keep a Sway without Xwayland. BASE is the smoke image's tag. See README.md.
ARG BASE=swaydesk-smoke:debian13
FROM ${BASE}
USER root
RUN apt-get update && apt-get install -y --no-install-recommends rofi xwayland jq && rm -rf /var/lib/apt/lists/*
