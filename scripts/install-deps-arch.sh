#!/usr/bin/env bash
# Installe tout ce qu'il faut pour compiler ET lancer Osmium Browser sur OsmiumOS (Arch).
#   sudo ./scripts/install-deps-arch.sh
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
    echo "Lance ce script avec sudo : sudo $0"
    exit 1
fi

# Dépendances de Servo (liste issue de la documentation de Servo pour Arch)
pacman -S --needed --noconfirm \
    base-devel git curl python cmake clang llvm gperf ccache \
    dbus freetype2 harfbuzz libunwind \
    libx11 libxcursor libxrandr libxi libxkbcommon libxkbcommon-x11 \
    mesa vulkan-icd-loader \
    gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav \
    noto-fonts noto-fonts-cjk noto-fonts-emoji

# Rust (seulement utile pour compiler soi-même). Si Rust est déjà installé
# (paquet « rust » ou « rustup »), on n'y touche pas : les deux sont en conflit.
if ! pacman -Qq rust >/dev/null 2>&1 && ! pacman -Qq rustup >/dev/null 2>&1; then
    pacman -S --needed --noconfirm rustup
    UTILISATEUR="${SUDO_USER:-}"
    if [ -n "$UTILISATEUR" ]; then
        sudo -u "$UTILISATEUR" rustup default stable
    fi
fi

echo "==> Dépendances installées. Tu peux lancer : ./scripts/build.sh --low-ram"
