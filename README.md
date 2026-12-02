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

Documentation : [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md),
[`docs/DEPENDENCIES.md`](docs/DEPENDENCIES.md).
