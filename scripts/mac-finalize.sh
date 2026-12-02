#!/usr/bin/env bash
# macOS : insère LibreOffice.app dans l'app construite, signe l'ensemble
# (Developer ID si disponible, sinon signature ad hoc), puis crée la DMG et
# la fait notariser si les identifiants Apple sont fournis.
#
# Variables : APPLE_SIGNING_IDENTITY, APPLE_ID, APPLE_PASSWORD, APPLE_TEAM_ID
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$(find "$ROOT/target/release/bundle/macos" -maxdepth 1 -name '*.app' | head -1)"
[ -d "$APP" ] || { echo "app introuvable" >&2; exit 1; }
LO="$ROOT/src-tauri/resources/sidecars/LibreOffice.app"
mkdir -p "$APP/Contents/Resources/sidecars"
ditto "$LO" "$APP/Contents/Resources/sidecars/LibreOffice.app"

IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
ENT="$ROOT/src-tauri/packaging/macos/entitlements.plist"
# Signature de l'intérieur vers l'extérieur : composants embarqués, puis l'app.
# LibreOffice.app garde la signature de The Document Foundation.
find "$APP/Contents/Resources/sidecars/qpdf" "$APP/Contents/Resources/sidecars/tesseract" "$APP/Contents/Resources/pdfium" -type f \( -perm -u+x -o -name '*.dylib' \) -print0 |
  xargs -0 codesign --force --timestamp --options runtime --sign "$IDENTITY"
codesign --force --timestamp --options runtime --entitlements "$ENT" --sign "$IDENTITY" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"

# Archive de mise à jour : refaite après l'insertion de LibreOffice, puis
# signée avec la clé des mises à jour (si fournie).
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  TAR="$APP.tar.gz"
  rm -f "$TAR" "$TAR.sig"
  tar -czf "$TAR" -C "$(dirname "$APP")" "$(basename "$APP")"
  (cd "$ROOT" && npx tauri signer sign "$TAR")
fi

VERSION="$(node -p "require('$ROOT/package.json').version")"
DMG="$ROOT/target/release/bundle/La-Boite-PDF_${VERSION}_$(uname -m).dmg"
rm -f "$DMG"
STAGE="$(mktemp -d)"
ditto "$APP" "$STAGE/$(basename "$APP")"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "La Boîte PDF" -srcfolder "$STAGE" -ov -format UDZO "$DMG"
[ "$IDENTITY" != "-" ] && codesign --force --timestamp --sign "$IDENTITY" "$DMG"

if [ -n "${APPLE_ID:-}" ] && [ -n "${APPLE_PASSWORD:-}" ] && [ -n "${APPLE_TEAM_ID:-}" ]; then
  xcrun notarytool submit "$DMG" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
  xcrun stapler staple "$DMG"
  echo "DMG signée et notarisée : $DMG"
else
  echo "::warning::DMG non notarisée (identifiants Apple absents) : $DMG"
fi
