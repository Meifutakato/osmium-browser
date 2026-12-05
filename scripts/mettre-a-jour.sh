#!/usr/bin/env bash
# Met à jour Osmium Browser.
#
#   ~/osmium-browser/scripts/mettre-a-jour.sh          -> télécharge la dernière version tout seul
#   ~/osmium-browser/scripts/mettre-a-jour.sh plus     -> idem pour Osmium Browser+
#   ~/osmium-browser/scripts/mettre-a-jour.sh zip      -> installe le zip le plus récent des
#                                                         Téléchargements (pour tester une branche)
set -euo pipefail

cd "$(dirname "$0")/.."

# Installé en paquet (OsmiumOS, phase7y_navigateur.sh) : les mises à jour passent par pacman.
if [ "${1:-}" != "zip" ] && pacman -Q osmium-browser-bin >/dev/null 2>&1; then
    echo "Osmium Browser est installé en paquet : mets-le à jour avec"
    echo "    sudo pacman -Syu"
    echo "(ou la fenêtre Mises à jour d'OsmiumOS)."
    exit 0
fi

DEPOT="Meifutakato/osmium-browser"
MODE="${1:-auto}"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

if [ "$MODE" = "zip" ]; then
    DOSSIER=""
    for d in "$HOME/Téléchargements" "$HOME/Downloads"; do
        if [ -d "$d" ]; then DOSSIER="$d"; break; fi
    done
    ZIP=$(ls -t "$DOSSIER"/osmium-browser-linux-x86_64*.zip 2>/dev/null | head -n 1 || true)
    if [ -z "$ZIP" ]; then
        echo "Aucun zip osmium-browser-linux-x86_64 dans ${DOSSIER:-Téléchargements}."
        exit 1
    fi
    echo "==> Zip le plus récent : $ZIP"
    unzip -q -o "$ZIP" -d "$TMP"
    ./scripts/installer.sh "$TMP/osmium-browser"
    rm -f "$DOSSIER"/osmium-browser-linux-x86_64*.zip
    echo "==> Zips supprimés de $DOSSIER"
    exit 0
fi

BINAIRE="osmium-browser"
[ "$MODE" = "plus" ] && BINAIRE="osmium-browser-plus"

URL="https://github.com/$DEPOT/releases/download/dernier/$BINAIRE"
echo "==> Téléchargement de la dernière version : $URL"
if ! curl -fL --progress-bar -o "$TMP/osmium-browser" "$URL"; then
    echo "Téléchargement impossible (pas de connexion, ou compilation pas encore terminée)."
    echo "Vérifie l'onglet Actions sur GitHub, ou utilise : $0 zip"
    exit 1
fi
chmod +x "$TMP/osmium-browser"
./scripts/installer.sh "$TMP/osmium-browser"
echo "==> Lance le navigateur avec : osmium-browser"
