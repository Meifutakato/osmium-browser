#!/usr/bin/env bash
# Ajoute un fichier d'échange (swap) pour compiler Servo avec peu de RAM.
#   sudo ./scripts/swap.sh        -> crée /swapfile de 8 Go
#   sudo ./scripts/swap.sh 12     -> crée /swapfile de 12 Go
#   sudo ./scripts/swap.sh off    -> désactive et supprime /swapfile
#
# Le swap n'est PAS rendu permanent : il disparaît au redémarrage
# (le fichier reste, relance le script pour le réactiver).
set -euo pipefail

SWAPFILE=/swapfile

if [ "$(id -u)" -ne 0 ]; then
    echo "Lance ce script avec sudo : sudo $0 $*"
    exit 1
fi

if [ "${1:-}" = "off" ]; then
    swapoff "$SWAPFILE" 2>/dev/null || true
    rm -f "$SWAPFILE"
    echo "==> Swap désactivé et supprimé."
    exit 0
fi

TAILLE_GO="${1:-8}"

if swapon --show=NAME --noheadings | grep -qx "$SWAPFILE"; then
    echo "==> $SWAPFILE est déjà actif."
    swapon --show
    exit 0
fi

if [ ! -f "$SWAPFILE" ]; then
    echo "==> Création de $SWAPFILE (${TAILLE_GO} Go)…"
    # Compatible btrfs (pas de copy-on-write) et ext4
    if [ "$(stat -f -c %T /)" = "btrfs" ]; then
        btrfs filesystem mkswapfile --size "${TAILLE_GO}g" "$SWAPFILE"
    else
        dd if=/dev/zero of="$SWAPFILE" bs=1M count=$((TAILLE_GO * 1024)) status=progress
        chmod 600 "$SWAPFILE"
        mkswap "$SWAPFILE"
    fi
fi

swapon "$SWAPFILE"
echo "==> Swap actif :"
swapon --show
