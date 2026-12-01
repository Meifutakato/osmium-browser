#!/usr/bin/env bash
# Installe la dernière version d'Osmium Browser téléchargée depuis GitHub.
#
# 1. Télécharger le zip dans GitHub > Actions > dernière compilation > Artifacts
# 2. Lancer : ~/osmium-browser/scripts/mettre-a-jour.sh
#
# Le script prend le zip le plus récent dans Téléchargements (même s'il s'appelle
# « … (3).zip »), l'installe, puis supprime les zips devenus inutiles.
set -euo pipefail

cd "$(dirname "$0")/.."

DOSSIER=""
for d in "$HOME/Téléchargements" "$HOME/Downloads"; do
    if [ -d "$d" ]; then DOSSIER="$d"; break; fi
done
if [ -z "$DOSSIER" ]; then
    echo "Dossier Téléchargements introuvable."
    exit 1
fi

# Zip le plus récent (communauté uniquement, pas la version plus)
ZIP=$(ls -t "$DOSSIER"/osmium-browser-linux-x86_64*.zip 2>/dev/null | head -n 1 || true)
if [ -z "$ZIP" ]; then
    echo "Aucun zip osmium-browser-linux-x86_64 dans $DOSSIER."
    echo "Télécharge-le d'abord : GitHub > Actions > dernière compilation > Artifacts"
    exit 1
fi
echo "==> Zip le plus récent : $ZIP"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
unzip -q -o "$ZIP" -d "$TMP"

./scripts/installer.sh "$TMP/osmium-browser"

# Ménage : on supprime tous les zips et l'ancien dossier décompressé
rm -f "$DOSSIER"/osmium-browser-linux-x86_64*.zip
rm -rf "$DOSSIER/osmium-browser-linux-x86_64"
echo "==> Zips supprimés de $DOSSIER"
echo "==> Lance le navigateur avec : osmium-browser"
