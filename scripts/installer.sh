#!/usr/bin/env bash
# Installe Osmium Browser pour l'utilisateur courant : il apparaît dans le menu
# des applications et se lance avec la commande `osmium-browser`.
#
#   ./scripts/installer.sh                       -> cherche le binaire tout seul
#   ./scripts/installer.sh chemin/osmium-browser -> utilise ce binaire
#
# Pas besoin de sudo.
set -euo pipefail

cd "$(dirname "$0")/.."

BINAIRE="${1:-}"
if [ -z "$BINAIRE" ]; then
    for candidat in \
        dist/osmium-browser \
        "$HOME/Téléchargements/osmium-browser-linux-x86_64/osmium-browser" \
        "$HOME/Downloads/osmium-browser-linux-x86_64/osmium-browser"; do
        if [ -f "$candidat" ]; then BINAIRE="$candidat"; break; fi
    done
fi
if [ -z "$BINAIRE" ]; then
    # On ignore ~/.local/bin : c'est là que le navigateur est installé, pas une nouvelle version.
    BINAIRE=$(find "$HOME" -maxdepth 4 -type f -name osmium-browser \
        -not -path "$HOME/.local/*" 2>/dev/null | head -n 1 || true)
fi
if [ -z "$BINAIRE" ] || [ ! -f "$BINAIRE" ]; then
    echo "Binaire osmium-browser introuvable."
    echo "Donne son chemin : ./scripts/installer.sh ~/Téléchargements/.../osmium-browser"
    exit 1
fi

echo "==> Binaire trouvé : $BINAIRE"
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications"

# Icône d'Osmium Browser (menu des applications, barre des tâches)
DOSSIER_ICONES="$HOME/.local/share/icons/hicolor/scalable/apps"
mkdir -p "$DOSSIER_ICONES"
if [ -f data/osmium-browser.svg ]; then
    install -m 644 data/osmium-browser.svg "$DOSSIER_ICONES/osmium-browser.svg"
    gtk-update-icon-cache -q -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
fi
install -m 755 "$BINAIRE" "$HOME/.local/bin/osmium-browser"

cat > "$HOME/.local/share/applications/osmium-browser.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Osmium Browser
GenericName=Navigateur web
Comment=Navigateur web d'OsmiumOS basé sur Servo
Exec=$HOME/.local/bin/osmium-browser %u
Icon=osmium-browser
Terminal=false
Categories=Network;WebBrowser;
MimeType=text/html;x-scheme-handler/http;x-scheme-handler/https;
StartupWMClass=osmium-browser
EOF

update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

echo "==> Installé !"
echo "    - Menu des applications : « Osmium Browser »"
echo "    - Terminal : osmium-browser   (ou : osmium-browser wikipedia.org)"
# Arch n'ajoute pas ~/.local/bin au PATH par défaut : on l'ajoute dans ~/.bashrc
LIGNE='export PATH="$HOME/.local/bin:$PATH"'
if ! grep -qsF "$LIGNE" "$HOME/.bashrc"; then
    printf '\n# Ajouté par Osmium Browser\n%s\n' "$LIGNE" >> "$HOME/.bashrc"
    echo "    - ~/.local/bin ajouté au PATH dans ~/.bashrc"
fi
case ":$PATH:" in
    *":$HOME/.local/bin:"*) ;;
    *) echo "    ⚠ Ouvre un NOUVEAU terminal pour que la commande osmium-browser soit trouvée."
       echo "      (ou lance directement : ~/.local/bin/osmium-browser)" ;;
esac
