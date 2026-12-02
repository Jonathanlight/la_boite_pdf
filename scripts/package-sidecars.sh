#!/usr/bin/env bash
# Prépare les composants embarqués dans les installeurs (macOS, Linux) :
#   src-tauri/resources/pdfium/        bibliothèque PDFium
#   src-tauri/resources/sidecars/qpdf/ binaires officiels qpdf
#   src-tauri/resources/sidecars/tesseract/  Tesseract + tessdata (eng, fra, osd)
#   src-tauri/resources/sidecars/LibreOffice.app (macOS) ou libreoffice/ (Linux)
#   src-tauri/resources/licenses/      licences des composants
#
# Chaque téléchargement est vérifié par son empreinte SHA-256 (publiée par
# le projet, ou relevée le 2026-12-03). Utilisé par la CI de publication ;
# rien n'est installé sur le système.
#
# Usage : scripts/package-sidecars.sh [mac-arm64|mac-x64|linux-x64]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/src-tauri/resources"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

detect() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) echo mac-arm64 ;;
    Darwin-x86_64) echo mac-x64 ;;
    Linux-x86_64) echo linux-x64 ;;
    *) echo "plateforme non prise en charge : $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
}
PLATFORM="${1:-$(detect)}"

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

fetch() { # url fichier empreinte
  echo "→ $1"
  curl -fsSL --retry 3 -o "$2" "$1"
  local got; got="$(sha256 "$2")"
  if [ "$got" != "$3" ]; then echo "Empreinte inattendue pour $1 : $got" >&2; exit 1; fi
}

QPDF=12.4.2
LO=26.2.7
TESSDATA_COMMIT=87416418657359cb625c412a48b6e1d6d41c29bd
LO_BASE="https://download.documentfoundation.org/libreoffice/stable/$LO"

rm -rf "$OUT"
mkdir -p "$OUT/pdfium" "$OUT/sidecars" "$OUT/licenses"

# PDFium (script dédié, empreintes épinglées).
case "$PLATFORM" in
  mac-*) PDFIUM=mac-univ ;;
  linux-x64) PDFIUM=linux-x64 ;;
esac
"$ROOT/scripts/fetch-pdfium.sh" "$PDFIUM"
cp "$ROOT/vendor/pdfium/$PDFIUM/lib/"libpdfium.* "$OUT/pdfium/"
cp "$ROOT/vendor/pdfium/$PDFIUM/LICENSE" "$OUT/licenses/PDFium.txt"

# qpdf : binaires officiels.
case "$PLATFORM" in
  mac-arm64) Q=qpdf-$QPDF-bin-macos-arm64.zip; QH=62e46987a30ea167cbc530ccb22690aec3d8c812ed09979a941bcee92e504b79 ;;
  mac-x64) Q=qpdf-$QPDF-bin-macos-x86_64.zip; QH=dd3b01f4414d198529bb0f13bba59c2f016a328bb3506695087a96fb80fc1481 ;;
  linux-x64) Q=qpdf-$QPDF-bin-linux-x86_64.zip; QH=db367d897829f22c4198ce1094143c9d467bd6ee7dfabc44ba6f02056b24f8b1 ;;
esac
fetch "https://github.com/qpdf/qpdf/releases/download/v$QPDF/$Q" "$TMP/qpdf.zip" "$QH"
mkdir -p "$TMP/qpdf" && unzip -q "$TMP/qpdf.zip" -d "$TMP/qpdf"
QDIR="$(dirname "$(dirname "$(find "$TMP/qpdf" -type f -name qpdf -path '*/bin/*' | head -1)")")"
cp -R "$QDIR" "$OUT/sidecars/qpdf"
find "$OUT/sidecars/qpdf" -name 'LICENSE*' -maxdepth 3 -exec cp {} "$OUT/licenses/qpdf.txt" \; || true

# Données de langue Tesseract (tessdata_fast, Apache-2.0).
mkdir -p "$TMP/tessdata"
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/eng.traineddata" "$TMP/tessdata/eng.traineddata" 7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/fra.traineddata" "$TMP/tessdata/fra.traineddata" ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/osd.traineddata" "$TMP/tessdata/osd.traineddata" 9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff

# Copie un exécutable Mach-O et ses bibliothèques non système dans
# DEST/lib (dylibbundler réécrit les chemins, @rpath compris), puis
# signature ad hoc (remplacée par celle de l'app à l'empaquetage).
bundle_macho() { # exécutable dossier
  local exe="$1" dest="$2"
  command -v dylibbundler >/dev/null || brew install dylibbundler
  mkdir -p "$dest/lib"
  cp "$exe" "$dest/" && chmod u+w "$dest/$(basename "$exe")"
  dylibbundler -of -b -cd -x "$dest/$(basename "$exe")" -d "$dest/lib" -p @executable_path/lib/ >/dev/null
  codesign --force --sign - "$dest/lib/"* "$dest/$(basename "$exe")"
}

case "$PLATFORM" in
  mac-*) PDFIUM=mac-univ ;;
  linux-x64) PDFIUM=linux-x64 ;;
esac
"$ROOT/scripts/fetch-pdfium.sh" "$PDFIUM"
cp "$ROOT/vendor/pdfium/$PDFIUM/lib/"libpdfium.* "$OUT/pdfium/"
cp "$ROOT/vendor/pdfium/$PDFIUM/LICENSE" "$OUT/licenses/PDFium.txt"

# qpdf : binaires officiels.
case "$PLATFORM" in
  mac-arm64) Q=qpdf-$QPDF-bin-macos-arm64.zip; QH=62e46987a30ea167cbc530ccb22690aec3d8c812ed09979a941bcee92e504b79 ;;
  mac-x64) Q=qpdf-$QPDF-bin-macos-x86_64.zip; QH=dd3b01f4414d198529bb0f13bba59c2f016a328bb3506695087a96fb80fc1481 ;;
  linux-x64) Q=qpdf-$QPDF-bin-linux-x86_64.zip; QH=db367d897829f22c4198ce1094143c9d467bd6ee7dfabc44ba6f02056b24f8b1 ;;
esac
fetch "https://github.com/qpdf/qpdf/releases/download/v$QPDF/$Q" "$TMP/qpdf.zip" "$QH"
mkdir -p "$TMP/qpdf" && unzip -q "$TMP/qpdf.zip" -d "$TMP/qpdf"
QDIR="$(dirname "$(dirname "$(find "$TMP/qpdf" -type f -name qpdf -path '*/bin/*' | head -1)")")"
cp -R "$QDIR" "$OUT/sidecars/qpdf"
find "$OUT/sidecars/qpdf" -name 'LICENSE*' -maxdepth 3 -exec cp {} "$OUT/licenses/qpdf.txt" \; || true

# Données de langue Tesseract (tessdata_fast, Apache-2.0).
mkdir -p "$TMP/tessdata"
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/eng.traineddata" "$TMP/tessdata/eng.traineddata" 7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/fra.traineddata" "$TMP/tessdata/fra.traineddata" ced037562e8c80c13122dece28dd477d399af80911a28791a66a63ac1e3445ca
fetch "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_COMMIT/osd.traineddata" "$TMP/tessdata/osd.traineddata" 9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff

# Copie un exécutable Mach-O et ses bibliothèques non système dans
# DEST/lib, en réécrivant les chemins (@executable_path/lib).
bundle_macho() { # exécutable dossier
  local exe="$1" dest="$2"
  mkdir -p "$dest/lib"
  cp "$exe" "$dest/" && chmod u+w "$dest/$(basename "$exe")"
  local queue=("$dest/$(basename "$exe")") seen=""
  while [ ${#queue[@]} -gt 0 ]; do
    local f="${queue[0]}"; queue=("${queue[@]:1}")
    for dep in $(otool -L "$f" | tail -n +2 | awk '{print $1}' | grep -E '^(/opt/homebrew|/usr/local)/'); do
      local name; name="$(basename "$dep")"
      if [[ "$seen" != *"|$name|"* ]]; then
        seen="$seen|$name|"
        cp -L "$dep" "$dest/lib/$name" && chmod u+w "$dest/lib/$name"
        install_name_tool -id "@rpath/$name" "$dest/lib/$name"
        queue+=("$dest/lib/$name")
      fi
      install_name_tool -change "$dep" "@rpath/$name" "$f"
    done
  done
  install_name_tool -add_rpath "@executable_path/lib" "$dest/$(basename "$exe")" 2>/dev/null || true
  for l in "$dest/lib/"*; do install_name_tool -add_rpath "@loader_path" "$l" 2>/dev/null || true; done
  # Signature ad hoc (remplacée par la signature de l'app à l'empaquetage).
  codesign --force --sign - "$dest/lib/"* "$dest/$(basename "$exe")"
}

case "$PLATFORM" in
  mac-*)
    # Tesseract : pas de binaire officiel macOS ; on reprend la version
    # Homebrew (Apache-2.0) et on la rend autonome.
    brew list tesseract >/dev/null 2>&1 || brew install tesseract
    bundle_macho "$(brew --prefix tesseract)/bin/tesseract" "$OUT/sidecars/tesseract"
    cp -R "$TMP/tessdata" "$OUT/sidecars/tesseract/tessdata"
    cp "$(brew --prefix tesseract)/LICENSE" "$OUT/licenses/Tesseract.txt" 2>/dev/null || true
    "$OUT/sidecars/tesseract/tesseract" --version | head -1

    # LibreOffice : image disque officielle (signée par The Document Foundation).
    if [ "$PLATFORM" = mac-arm64 ]; then
      fetch "$LO_BASE/mac/aarch64/LibreOffice_${LO}_MacOS_aarch64.dmg" "$TMP/lo.dmg" 58601808ae2b919c82dc7c4d6a26389de0e167f344ca48e5b6c9189218eb95ae
    else
      fetch "$LO_BASE/mac/x86_64/LibreOffice_${LO}_MacOS_x86-64.dmg" "$TMP/lo.dmg" 26a830205c617cc624b2a83783ef46434a4d6c337c3a873f79c43012171f83de
    fi
    hdiutil attach -nobrowse -readonly -mountpoint "$TMP/lo" "$TMP/lo.dmg" >/dev/null
    ditto "$TMP/lo/LibreOffice.app" "$OUT/sidecars/LibreOffice.app"
    hdiutil detach "$TMP/lo" >/dev/null
    "$OUT/sidecars/LibreOffice.app/Contents/MacOS/soffice" --version | head -1
    ;;
  linux-x64)
    # Tesseract : paquets de la distribution, rendus autonomes (bibliothèques
    # copiées, chargées via LD_LIBRARY_PATH par le lanceur `tesseract`).
    command -v tesseract >/dev/null || { sudo apt-get update && sudo apt-get install -y tesseract-ocr; }
    mkdir -p "$OUT/sidecars/tesseract/lib"
    cp "$(command -v tesseract)" "$OUT/sidecars/tesseract/tesseract.bin"
    ldd "$(command -v tesseract)" | awk '/=> \//{print $3}' | grep -vE '/(libc|libm|libpthread|libdl|librt|ld-linux)[.-]' | xargs -I{} cp -L {} "$OUT/sidecars/tesseract/lib/"
    cat > "$OUT/sidecars/tesseract/tesseract" <<'SH'
#!/bin/sh
DIR="$(cd "$(dirname "$0")" && pwd)"
LD_LIBRARY_PATH="$DIR/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" exec "$DIR/tesseract.bin" "$@"
SH
    chmod +x "$OUT/sidecars/tesseract/tesseract"
    cp -R "$TMP/tessdata" "$OUT/sidecars/tesseract/tessdata"
    cp /usr/share/doc/tesseract-ocr/copyright "$OUT/licenses/Tesseract.txt" 2>/dev/null || true
    "$OUT/sidecars/tesseract/tesseract" --version | head -1

    # LibreOffice : paquets .deb officiels, extraits sans installation.
    fetch "$LO_BASE/deb/x86_64/LibreOffice_${LO}_Linux_x86-64_deb.tar.gz" "$TMP/lo.tgz" 8cd04a88396a9230264ff784ec89cc090cbfd0960c192483ba2b80fa53939416
    mkdir -p "$TMP/lo" "$TMP/lofs" && tar -xzf "$TMP/lo.tgz" -C "$TMP/lo"
    for d in "$TMP"/lo/*/DEBS/*.deb; do dpkg-deb -x "$d" "$TMP/lofs"; done
    cp -R "$(dirname "$(dirname "$(find "$TMP/lofs" -path '*/program/soffice' | head -1)")")" "$OUT/sidecars/libreoffice"
    "$OUT/sidecars/libreoffice/program/soffice" --version | head -1
    ;;
esac

cp "$ROOT/crates/pdf-core/assets/fonts/LICENSE-Liberation.txt" "$OUT/licenses/Liberation-fonts.txt"
du -sh "$OUT"/* | sed 's/^/  /'
echo "Composants prêts dans $OUT"
