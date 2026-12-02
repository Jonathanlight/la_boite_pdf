# Dépendances

Règles :

- aucune dépendance AGPL (Ghostscript, MuPDF…) sans accord explicite ;
- aucune dépendance qui fasse des appels réseau d'elle-même ;
- avant tout ajout, vérifier la licence et la maintenance, puis consigner la
  dépendance ici.

Vérification de toute l'arborescence (2026-12-02) : `cargo metadata` couvre
491 crates et `license-checker` les dépendances npm de production. Résultat :
aucune licence GPL ou AGPL.

- `r-efi` est sous triple licence (MIT, Apache-2.0 ou LGPL-2.1) : on
  l'utilise sous MIT.
- Cinq crates MPL-2.0 sont tirées par la pile Tauri (copyleft au niveau du
  fichier, compatible avec une app MIT tant qu'elles ne sont pas modifiées).

## Rust

| Crate | Version | Licence | Rôle | Maintenance |
|---|---|---|---|---|
| lopdf | 0.47 | MIT | structure PDF : pages, objets, chiffrement | active (release 2026) |
| pdfium-render | 0.9.6 | MIT OR Apache-2.0 | liaison PDFium : rendu, texte | active |
| image | 0.25 | MIT OR Apache-2.0 | encodage PNG des rendus | active |
| tauri | 2.13 | MIT OR Apache-2.0 | shell de l'app (Tauri 3 est encore en alpha) | active |
| tauri-plugin-dialog | 2.9 | MIT OR Apache-2.0 | dialogues ouvrir/enregistrer | active |
| tauri-plugin-opener | 2.7 | MIT OR Apache-2.0 | « Afficher dans le dossier » | active |
| keyring | 4.2 (API `v1`) | MIT OR Apache-2.0 | clé du coffre dans le trousseau système | active |
| aes-gcm | 0.10 | MIT OR Apache-2.0 | chiffrement du coffre (audité par NCC Group) | RustCrypto |
| zeroize | 1 | MIT OR Apache-2.0 | effacement des secrets en mémoire | RustCrypto |
| rayon | 1.12 | MIT OR Apache-2.0 | pool de threads de la file de tâches | active |
| serde / serde_json | 1 | MIT OR Apache-2.0 | options d'outils en JSON | active |
| thiserror | 2 | MIT OR Apache-2.0 | erreurs | active |
| parking_lot | 0.13 | MIT OR Apache-2.0 | verrous | active |
| uuid | 1 | MIT OR Apache-2.0 | identifiants de tâches et d'éléments | active |
| tempfile | 3 | MIT OR Apache-2.0 | dossiers temporaires | active |
| clap | 4.6 | MIT OR Apache-2.0 | CLI | active |
| tracing / tracing-subscriber | 0.1 / 0.3 | MIT | journaux | active |

Écarts de version assumés :

- **aes-gcm 0.10** plutôt que 0.11 : la 0.11 change d'écosystème
  `rand_core`. La 0.10.3 est la version stable la plus utilisée et elle est
  auditée.
- **keyring 4** expose deux API. On utilise `v1` (`Entry::new`,
  `get_secret`, `set_secret`), qui suffit pour une seule clé. La
  documentation de keyring conseille `keyring-core` aux applications qui
  veulent choisir finement leur stockage ; à réévaluer au J1 si Touch ID ou
  Windows Hello imposent un stockage protégé.

## Binaires et composants embarqués

| Composant | Version | Licence | Source | Usage |
|---|---|---|---|---|
| PDFium | chromium/8125 | BSD-3-Clause (+ tiers Apache-2.0, voir `vendor/pdfium/*/licenses`) | [bblanchon/pdfium-binaries](https://github.com/bblanchon/pdfium-binaries) (scripts MIT), empreintes SHA-256 épinglées dans `scripts/fetch-pdfium.sh` | rendu, texte, tests visuels |
| qpdf | 12.x | Apache-2.0 | paquets officiels | chiffrement, réparation, linéarisation (J4) ; `qpdf --check` dans les tests |
| Tesseract + tessdata fra/eng | 5.x | Apache-2.0 | à empaqueter au J5 | OCR |
| LibreOffice | 25.x | MPL-2.0 | à empaqueter au J5 (processus séparé, non modifié) | Office → PDF |

Note sur les empreintes de PDFium : elles ont été relevées au premier
téléchargement, le 2026-12-02. Elles détectent toute modification
ultérieure, mais pas une compromission antérieure à ce relevé.

## Front-end (npm, versions exactes)

| Paquet | Version | Licence | Rôle |
|---|---|---|---|
| react / react-dom | 18.3.1 | MIT | interface (React 18 demandé ; la 19 existe) |
| pdfjs-dist | 6.5.438 | Apache-2.0 | rendu et visionneuse |
| perfect-freehand | 1.2.3 | MIT | tracé manuscrit (J1) |
| zustand | 5.1.0 | MIT | état |
| i18next / react-i18next | 27.2.10 / 18.0.3 | MIT | traductions FR/EN |
| @tanstack/react-virtual | 3.14.31 | MIT | grilles de miniatures virtualisées |
| @tauri-apps/api, plugin-dialog, plugin-opener | 2.x | MIT OR Apache-2.0 | pont vers Rust |
| @fontsource-variable/inter | 5.3.0 | OFL-1.1 | police Inter embarquée (aucun chargement réseau) |
| tailwindcss / @tailwindcss/vite | 4.3.5 | MIT | styles |
| vite | 8.4.1 | MIT | build |
| typescript | 5.9.3 | Apache-2.0 | TypeScript 7 existe, mais typescript-eslint exige < 6.1 |
| eslint, typescript-eslint, eslint-plugin-react-hooks | 10 / 8.74 / 7.1 | MIT | lint |
| vitest | 5.1.2 | MIT | tests front |

## Prévues (non ajoutées)

| Dépendance | Licence | Jalon | Note |
|---|---|---|---|
| mozjpeg (crate) | IJG + BSD-3 + zlib | J4 | recodage JPEG ; vérifier la compilation croisée Windows/ARM |
| zip | MIT | J3 | sortie ZIP |
| argon2 | MIT OR Apache-2.0 | J1 | dérivation de clé pour l'export chiffré de la bibliothèque |
| crates CMS/PAdES | à évaluer | J2 | étude comparative avant de choisir |
| polices manuscrites | OFL-1.1 | J1 | 6 à 8 polices, embarquées |
