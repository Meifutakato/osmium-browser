#!/usr/bin/env bash
# Compile Osmium Browser.
#
#   ./scripts/build.sh                 -> Osmium Browser  (Servo officiel)
#   ./scripts/build.sh plus            -> Osmium Browser+ (fork Meifutakato/servo, branche osmium-patches)
#   ./scripts/build.sh --low-ram       -> pour les machines avec moins de 16 Go de RAM
#   ./scripts/build.sh plus --low-ram  -> les deux options ensemble
#
# Le binaire est copié dans ./dist/
set -euo pipefail

cd "$(dirname "$0")/.."

VERSION="communaute"
LOW_RAM=0
for arg in "$@"; do
    case "$arg" in
        plus) VERSION="plus" ;;
        communaute|community) VERSION="communaute" ;;
        --low-ram) LOW_RAM=1 ;;
        -h|--help) sed -n '2,10p' "$0"; exit 0 ;;
        *) echo "Option inconnue : $arg (voir --help)"; exit 1 ;;
    esac
done

PROFILE="release"
EXTRA=()
if [ "$LOW_RAM" = 1 ]; then
    PROFILE="lowram"
    # 2 compilations en parallèle seulement : plus lent mais beaucoup moins de RAM.
    EXTRA+=(-j 2)
    RAM_GO=$(awk '/MemTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)
    SWAP_GO=$(awk '/SwapTotal/ {printf "%d", $2/1024/1024}' /proc/meminfo)
    echo "RAM : ${RAM_GO} Go, swap : ${SWAP_GO} Go"
    if [ $((RAM_GO + SWAP_GO)) -lt 16 ]; then
        echo "⚠ Moins de 16 Go (RAM + swap). Lance d'abord : sudo ./scripts/swap.sh"
        echo "  (sinon la compilation risque d'être tuée par manque de mémoire)"
    fi
fi

if [ "$VERSION" = "plus" ]; then
    echo "==> Compilation d'Osmium Browser+ (Servo : Meifutakato/servo @ osmium-patches)"
    # Remplace le Servo officiel par le fork, sans toucher à Cargo.toml.
    export CARGO_TARGET_DIR="target-plus"
    cargo build --profile "$PROFILE" "${EXTRA[@]}" --features plus \
        --config 'patch."https://github.com/servo/servo".servo.git="https://github.com/Meifutakato/servo"' \
        --config 'patch."https://github.com/servo/servo".servo.branch="osmium-patches"'
    BIN_NAME="osmium-browser-plus"
else
    echo "==> Compilation d'Osmium Browser (Servo officiel)"
    export CARGO_TARGET_DIR="target"
    cargo build --profile "$PROFILE" "${EXTRA[@]}"
    BIN_NAME="osmium-browser"
fi

mkdir -p dist
cp "$CARGO_TARGET_DIR/$PROFILE/osmium-browser" "dist/$BIN_NAME"
echo "==> Terminé : dist/$BIN_NAME"
echo "    Lancer : ./dist/$BIN_NAME [adresse]"
