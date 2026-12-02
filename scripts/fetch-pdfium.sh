#!/usr/bin/env bash
# Télécharge PDFium (binaires précompilés bblanchon/pdfium-binaries) dans
# vendor/pdfium/<plateforme>/, en vérifiant l'empreinte SHA-256.
#
# Usage : scripts/fetch-pdfium.sh [mac-univ|linux-x64|linux-arm64|win-x64|win-arm64]
# Sans argument, la plateforme courante est détectée.
#
# La version est alignée sur la fonctionnalité `pdfium_latest` de
# pdfium-render (voir docs/DEPENDENCIES.md). Pour la changer, mettre à jour
# VERSION et les empreintes ensemble.
set -euo pipefail

VERSION="8125"
sha256_for() {
  case "$1" in
    mac-univ) echo 0cf06803b9a4acc489fc967a1b05990622ca1cf41fa027ff9cc89eeab9b19279 ;;
    linux-x64) echo e1c3ce6e270cb5e0c20816b379ad9f2c1309972697c505f508de92bf5e7d6659 ;;
    linux-arm64) echo 8b8818f2ec57d1b213d952ca6d7f0ffeca9d0110487d0e20ad83ba918bc92efa ;;
    win-x64) echo 9a964261760cff52570aabf038ab346d3a5034dd8b30d0d5fe8861235d356b8b ;;
    win-arm64) echo d394ba61991fb53f4d87f70988035f337d9e73f2bd2c3c1b966df8c43fcabb05 ;;
  esac
}

detect() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-*) echo mac-univ ;;
    Linux-x86_64) echo linux-x64 ;;
    Linux-aarch64) echo linux-arm64 ;;
    MINGW*-x86_64|MSYS*-x86_64|CYGWIN*-x86_64) echo win-x64 ;;
    MINGW*-aarch64|MSYS*-aarch64) echo win-arm64 ;;
    *) echo "plateforme non prise en charge : $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
}

PLATFORM="${1:-$(detect)}"
EXPECTED="$(sha256_for "$PLATFORM")"
[ -n "$EXPECTED" ] || { echo "plateforme inconnue : $PLATFORM" >&2; exit 1; }

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="$ROOT/vendor/pdfium/$PLATFORM"
if [ -f "$DEST/.version" ] && [ "$(cat "$DEST/.version")" = "$VERSION" ]; then
  echo "PDFium $VERSION déjà présent dans $DEST"
  exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$VERSION/pdfium-$PLATFORM.tgz"
echo "Téléchargement de $URL"
curl -fsSL -o "$TMP/pdfium.tgz" "$URL"

if command -v sha256sum >/dev/null; then
  ACTUAL="$(sha256sum "$TMP/pdfium.tgz" | cut -d' ' -f1)"
else
  ACTUAL="$(shasum -a 256 "$TMP/pdfium.tgz" | cut -d' ' -f1)"
fi
if [ "$ACTUAL" != "$EXPECTED" ]; then
  echo "Empreinte SHA-256 inattendue pour $PLATFORM : $ACTUAL" >&2
  exit 1
fi

rm -rf "$DEST"
mkdir -p "$DEST"
tar -xzf "$TMP/pdfium.tgz" -C "$DEST"
echo "$VERSION" > "$DEST/.version"
echo "PDFium $VERSION installé dans $DEST"
