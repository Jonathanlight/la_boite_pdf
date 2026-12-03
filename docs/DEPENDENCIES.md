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
| zip | 9 (deflate via zlib-rs) | MIT | sortie ZIP des fichiers multiples | active |
| qrcodegen | 1.8 | MIT | QR code du mode « depuis le mobile » | stable (implémentation de référence de Nayuki) |
| reqwest | 0.13 (rustls, sans fournisseur ; déjà présent via le module de mise à jour) | MIT OR Apache-2.0 | appels HTTPS aux services d'IA en ligne (J10), sur action explicite | active |
| rustls | 0.23 (ring) | Apache-2.0 / MIT / ISC | TLS des appels ci-dessus | active |
| tauri-plugin-updater | 2.14 | MIT OR Apache-2.0 | mises à jour signées, désactivées par défaut | officiel Tauri |
| tauri-plugin-single-instance | 2.5 | MIT OR Apache-2.0 | instance unique, fichiers transmis par « Ouvrir avec » | officiel Tauri |
| url | 2 | MIT OR Apache-2.0 | validation des adresses (HTML → PDF) | active |
| objc2, objc2-foundation, objc2-web-kit, block2 (macOS) | 0.6 / 0.3 / 0.3 / 0.6 | MIT | WKWebView.createPDF | déjà utilisés par Tauri (wry) |
| webview2-com, windows (Windows) | 0.39 / 0.62 | MIT | PrintToPdf de WebView2 | déjà utilisés par Tauri |
| webkit2gtk, gtk (Linux) | 3 / 0.19 | MIT | impression vers fichier | déjà utilisés par Tauri |
| mozjpeg | 0.10.13 (sans SIMD : ni nasm ni cmake) | IJG (+ BSD, zlib pour mozjpeg-sys) | recodage JPEG (Compresser) | active |
| tracing / tracing-subscriber | 0.1 / 0.3 | MIT | journaux | active |
| svgtypes | 0.16 | MIT OR Apache-2.0 | analyse des chemins et transforms SVG (signatures) | active (resvg) |
| regex | 1.13 (fonctionnalité `pdfium`) | MIT OR Apache-2.0 | recherche à censurer (texte, e-mail, téléphone, IBAN) ; taille des automates bornée à 1 Mio, pas de retour arrière exponentiel | active (rust-lang) |
| similar | 2.7 (fonctionnalité `pdfium`) | Apache-2.0 | différences de texte (Comparer), avec délai maximal | active (mitsuhiko) |
| rust_xlsxwriter | 0.102 (fonctionnalité `pdfium`, sans fonctionnalités par défaut) | MIT OR Apache-2.0 | écriture des classeurs PDF → Excel | active (auteur de XlsxWriter) |
| ttf-parser | 0.25 | MIT OR Apache-2.0 | métriques des polices Liberation incorporées (PDF/A) | active (harfbuzz) |
| roxmltree | 0.21 | MIT OR Apache-2.0 | lecture XML du SVG, sans entités externes | active |
| visioncortex | 0.9 | MIT OR Apache-2.0 | vectorisation des signatures importées | active |
| base64 | 0.22 | MIT OR Apache-2.0 | export de la bibliothèque, aperçu PNG | active |
| argon2 | 0.5 | MIT OR Apache-2.0 | dérivation de clé (verrouillage, export) | RustCrypto |
| robius-authentication | 0.3 | MIT | Touch ID / Windows Hello | active (projet Robius) |
| cms, x509-cert, der, spki, pkcs8, pkcs5, pkcs12 | 0.2.3, 0.2.5, 0.7, 0.7, 0.10, 0.7, 0.1 | MIT OR Apache-2.0 | PAdES : CMS, certificats, PKCS#12 | RustCrypto (pile stable, voir pades-evaluation.md) |
| rsa, p256, p384, ecdsa, signature | 0.9, 0.13, 0.13, 0.16, 2.2 | MIT OR Apache-2.0 | signer et vérifier | RustCrypto |
| sha1, sha2, hmac, rc2, des, cbc, rand_core | 0.10, 0.10, 0.12, 0.8, 0.8, 0.1, 0.6 | MIT OR Apache-2.0 | MAC et chiffrements PKCS#12 historiques | RustCrypto |

Choix écartés :

- **vtracer** (moteur de vectorisation de référence) : la 1.0.0 date de deux
  jours, et la 0.6.5 entraîne clap 2 et image 0.23, deux dépendances
  anciennes. On utilise directement son moteur, visioncortex, sur une image
  binaire.
- **Décodeur HEIC** : libheif est sous LGPL. Sous macOS, la conversion passe
  par `sips` (outil du système) ; ailleurs, le HEIC est refusé avec un
  message clair.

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
| qpdf | 12.4.2 | Apache-2.0 | binaires officiels GitHub (empreintes publiées) | chiffrement, réparation, linéarisation (J4) ; `qpdf --check` dans les tests |
| Tesseract + tessdata_fast eng/fra/osd | 5.4 ; tessdata au commit 8741641 | Apache-2.0 | Windows : UB Mannheim ; macOS : Homebrew rendu autonome ; Linux : paquets de la distribution | OCR |
| LibreOffice | 26.2.7 (branche « still ») | MPL-2.0 | images officielles (dmg, msi, deb), empreintes publiées ; processus séparé, non modifié | Office → PDF |

| Polices Liberation (Sans, Serif, Mono ; 12 styles) | 2.1.5 | SIL OFL 1.1 (`crates/pdf-core/assets/fonts/LICENSE-Liberation.txt`) | [liberationfonts/liberation-fonts](https://github.com/liberationfonts/liberation-fonts), archive SHA-256 `7191c669…f25d0` | incorporées dans les PDF/A à la place de Helvetica, Times, Courier et apparentées (métriques compatibles) ; ~4,4 Mo dans le binaire. L'OFL autorise l'incorporation dans des documents. |
| veraPDF (CI seulement) | 1.30.3, image Docker `verapdf/cli` | GPL-3.0+ / MPL-2.0 | [veraPDF](https://verapdf.org) | validation des sorties PDF/A en CI ; ni embarqué ni distribué |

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
| opentype.js | 2.0.0 | MIT | texte → contours pour les signatures tapées (build ESM importé explicitement) |
| @fontsource/{caveat, dancing-script, great-vibes, sacramento, allura, kalam, mrs-saint-delafield} | 5.3.0 | OFL-1.1 | polices manuscrites |
| @fontsource/homemade-apple | 5.3.0 | Apache-2.0 | police manuscrite |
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

## Problèmes connus des dépendances

- **opentype.js 2.0** lève une exception sur une table GSUB de Great Vibes
  (« lookupType 6, substFormat 2 not yet supported »). `fonts-core.ts`
  bascule alors sur une mise en page glyphe par glyphe (avance et
  crénage, sans substitution contextuelle). Le test couvre les 8 polices.
- **pkcs12 0.1** conserve l'enveloppe `[0] EXPLICIT` autour du contenu d'un
  sac au décodage, mais la retire à l'encodage. `identity::bag_content`
  la retire. Son type `EncryptedPrivateKeyInfo` est utilisé à la place de
  celui de `pkcs8`, qui refuse les PBE PKCS#12 (3DES, RC2).
- **rsa 0.9** : l'avis RUSTSEC-2023-0071 (Marvin) concerne le déchiffrement
  RSA, que nous n'utilisons pas (signature et vérification seulement).

## Version minimale de Rust

`rust-version = "1.92"`, imposée par Tauri 2.13 (lopdf demande 1.88).
- **lopdf 0.47** écrit une table xref invalide quand les identifiants
  d'objets ont des trous (après `prune_objects`). `assemble` appelle
  `renumber_objects()` juste après l'élagage, et qpdf --check passe sur les
  sorties (testé).
- **Métriques des polices standard** : `crates/pdf-core/src/metrics.rs` est
  généré depuis les tables Adobe Core14 reprises par pdf.js (Apache-2.0).

## Mentions de licence à reprendre dans « À propos » (J9)

- mozjpeg / libjpeg : « This software is based in part on the work of the
  Independent JPEG Group. »
- PDFium (BSD-3-Clause), pdf.js (Apache-2.0), qpdf (Apache-2.0), polices
  manuscrites (OFL-1.1 / Apache-2.0).
