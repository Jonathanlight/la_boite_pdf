# La Boîte PDF

Application de bureau de traitement de PDF, 100 % locale et hors ligne, pour
Windows, macOS et Linux. Aucun fichier ne quitte la machine, sans compte ni
télémétrie.

## Développement

Prérequis : Rust stable, Node 24+, qpdf (pour les tests) et, sous Linux,
les dépendances système de Tauri (voir `.github/workflows/ci.yml`).

```sh
npm install
scripts/fetch-pdfium.sh          # PDFium dans vendor/ (empreinte vérifiée)
npm run tauri dev                # lance l'app
```

Vérifications (identiques à la CI) :

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
npm run lint && npm run typecheck && npm test
```

CLI :

```sh
cargo run -p pdf-cli -- tools
cargo run -p pdf-cli -- rotate --options '{"angle":"90"}' -o sortie/ a.pdf b.pdf
```

Flux de travail : `cargo run -p pdf-cli -- run flux.json -o sortie/ *.pdf`.

## Publication

L'installeur macOS (DMG, Apple Silicon) embarque PDFium, qpdf, Tesseract
(fra, eng) et LibreOffice. Les installeurs Windows et Linux ne sont pas
construits en CI pour l'instant (scripts conservés). Il est construit par
`.github/workflows/release.yml` (tag `v*` ou lancement manuel) :
`scripts/package-sidecars.sh` / `.ps1` préparent les composants (empreintes
vérifiées), `scripts/mac-finalize.sh` insère LibreOffice, signe et fait
notariser sous macOS. Signature et notarisation n'ont lieu que si les
secrets correspondants existent (liste en tête du workflow).

## Documentation

- [Outils](docs/outils/README.md) : une page par outil (générée par
  `node scripts/gen-tool-docs.mjs`).
- [Architecture](docs/ARCHITECTURE.md), [dépendances et licences](docs/DEPENDENCIES.md),
  [étude des conversions depuis PDF](docs/etude-conversion-depuis-pdf.md),
  [évaluation PAdES](docs/pades-evaluation.md).
