# La Boîte PDF

**Une boîte à outils PDF complète, 100 % locale.** Signer, organiser, compresser,
convertir, censurer, comparer, automatiser : tout se fait sur votre ordinateur.
Pas de compte, pas de télémétrie, aucun fichier envoyé.

![Écran d'accueil de La Boîte PDF : les 33 outils classés par catégorie](docs/images/accueil.png)

| | |
|---|---|
| **Version** | 0.1.0 (première version) |
| **Plateforme** | macOS 11+ sur Apple Silicon (DMG) ; le code compile et est testé sous Windows et Linux |
| **Pile** | Tauri 2, Rust, React 18 et TypeScript |
| **Licence** | MIT |
| **Auteur** | Jonathan Kablan |

---

## Sommaire

- [Principes](#principes)
- [Fonctionnalités](#fonctionnalités)
- [Installation](#installation)
- [Ligne de commande](#ligne-de-commande)
- [Architecture](#architecture)
- [Développement](#développement)
- [Publication](#publication)
- [Limites connues](#limites-connues)
- [Documentation](#documentation)
- [Auteur et licence](#auteur-et-licence)

## Principes

- **Local par défaut.** Aucun appel réseau sans action explicite. Les seules
  exceptions sont la vérification des mises à jour (désactivable) et
  l'Assistant IA en ligne, désactivé par défaut.
- **L'original n'est jamais écrasé.** Chaque traitement produit un nouveau
  fichier, dans le dossier de votre choix.
- **Secrets protégés.** Les signatures sont rangées dans un coffre chiffré,
  dont la clé est gardée dans le trousseau du système. Aucun SVG n'est écrit
  en clair sur le disque. Les mots de passe de PDF et de certificats ne sont
  jamais stockés ni journalisés. Les clés d'API sont gardées dans le
  trousseau et ne sont jamais renvoyées à l'interface.
- **Censure réelle.** Le texte et les pixels sont supprimés du fichier, et non
  simplement recouverts d'un rectangle noir.
- **Pas de contournement.** « Déverrouiller » exige le mot de passe : aucune
  force brute.
- **Licences permissives.** Aucune dépendance AGPL (ni Ghostscript ni MuPDF).
  Chaque dépendance est consignée dans [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md).

## Fonctionnalités

33 outils, répartis en sept catégories, plus une bibliothèque de signatures.
Chaque outil a sa page dans [docs/outils](docs/outils/README.md).

### ✍️ Signer

- **Signature visuelle** : dessinée, tapée (huit polices manuscrites) ou
  importée depuis une image vectorisée. On pose aussi des paraphes, dates,
  mentions et cases, puis on aplatit le tout dans la page.
- **Mes signatures** : bibliothèque chiffrée, réutilisable dans les autres
  outils et les flux de travail.
- **Signature par certificat (PAdES B-B)** : import d'un `.p12`/`.pfx`,
  signature hors ligne en mise à jour incrémentale.
- **Vérification** : contrôle de l'intégrité, de la couverture du document et
  du certificat de chaque signature.

### 🗂️ Organiser

| Outil | Ce qu'il fait |
|---|---|
| Fusionner | Plusieurs PDF en un, dans l'ordre choisi, avec les signets |
| Diviser | Par plages, par paquets de N pages, page par page ou par taille maximale |
| Organiser | Réordonner, supprimer, dupliquer, faire pivoter, insérer des pages (vue en vignettes) |
| Faire pivoter | Tout le document, pages paires ou impaires, portrait ou paysage, ou une sélection |
| Numéros de pages | 9 positions, format libre (`Page {n} sur {total}`), police, pages en vis-à-vis |
| Rogner | À la souris ou par marges, avec détection automatique |
| Numériser | Photos ou téléphone : recadrage, redressement, couleur / gris / noir et blanc |

**Numérisation par téléphone :** l'app affiche un QR code. Le téléphone envoie
ses photos sur le réseau local, sans service tiers, grâce à un jeton à usage
unique.

### ⚡ Optimiser

| Outil | Ce qu'il fait |
|---|---|
| Compresser | Trois niveaux : recodage des images, nettoyage des objets, compression des flux |
| Réparer | Reconstruit la table des objets (qpdf) et produit un rapport |
| OCR | Calque de texte invisible et aligné (Tesseract, français et anglais), export en texte brut |

### 🔄 Convertir

| Vers PDF | Depuis PDF |
|---|---|
| Word (doc, docx, odt, rtf) | Word (titres, listes, tableaux, images) |
| PowerPoint (ppt, pptx, odp) | PowerPoint (texte modifiable à sa place) |
| Excel (xls, xlsx, ods, csv) | Excel (une feuille par tableau, nombres reconnus) |
| Images (JPG, PNG, WebP, TIFF, HEIC) | Images (PNG/JPEG de 36 à 600 ppp, ou images incorporées) |
| HTML (fichier local ou page web) | Markdown (titres, listes, tableaux, liens, images) |
| | PDF/A-1b, 2b, 3b (validé par veraPDF en CI) |

Les conversions vers PDF passent par LibreOffice, embarqué dans l'app. Les
conversions depuis PDF reposent sur une analyse de mise en page maison :
lignes, blocs, titres, listes, deux colonnes, tableaux avec ou sans filets.

### 🖊️ Modifier

- **Éditeur** : texte multiligne, images, rectangles, ellipses, lignes,
  flèches, dessin à main levée, surlignage.
- **Filigrane** : texte ou image, 9 positions ou mosaïque, opacité, rotation,
  au-dessus ou au-dessous du contenu.
- **Formulaires** : remplir, créer des champs (texte, date, case, radio,
  liste, signature), détecter automatiquement les champs, aplatir.

### 🔒 Sécurité

| Outil | Ce qu'il fait |
|---|---|
| Protéger | AES-256, mot de passe d'ouverture ou propriétaire, permissions |
| Déverrouiller | Retire la protection quand vous fournissez le mot de passe |
| Censurer | Zones tracées ou recherche (texte, regex, e-mails, téléphones, IBAN) ; suppression réelle, plus nettoyage des pièces jointes et des scripts |
| Comparer | Côte à côte (défilement synchronisé) ou superposé au pixel ; différences de texte listées ; rapport PDF |

### 🤖 Intelligence

- **Résumer** et **Traduire** avec un modèle installé sur la machine
  ([Ollama](https://ollama.com), adresse locale uniquement). La traduction
  réécrit chaque bloc à sa place.
- **Remplacer du texte** directement dans la page, avec une taille ajustée.
- **Assistant IA** (améliorer, corriger, rédiger, traduire) avec un modèle
  local ou un service en ligne : Claude, Gemini, ChatGPT, Mistral, Qwen,
  DeepSeek, ou un point d'accès compatible OpenAI. L'assistant en ligne est
  encadré ainsi :
  - chaque fournisseur est désactivé par défaut ;
  - la clé d'API est gardée dans le trousseau ;
  - l'envoi n'a lieu que sur action explicite, après un aperçu exact de ce
    qui part.

### ⚙️ Automatisation et confort

- **Flux de travail** : enchaîner des outils (par exemple Fusionner →
  Compresser → Signer → Protéger), les enregistrer et les rejouer sur un lot.
- **File de tâches** parallèle, avec progression et annulation.
- **Recherche d'outil** au clavier (`⌘K`), thèmes clair, sombre et système,
  interface en français et en anglais.
- **Intégration système** : « Ouvrir avec », glisser-déposer, instance unique.
- **Mises à jour** : vérification au démarrage, désactivable.

## Installation

1. Téléchargez `La-Boite-PDF_0.1.0_arm64.dmg` depuis les
   [Releases](https://github.com/Jonathanlight/la_boite_pdf/releases) ou les
   artefacts du workflow `release`.
2. Ouvrez la DMG et glissez **La Boîte PDF** dans *Applications*.
3. La DMG n'est pas encore signée ni notarisée. Au premier lancement, faites
   un clic droit sur l'app puis **Ouvrir**, ou passez par *Réglages Système →
   Confidentialité et sécurité → Ouvrir quand même*.

La DMG embarque PDFium, qpdf, Tesseract (fra, eng) et LibreOffice : rien
d'autre à installer. Ollama est facultatif ; il ne sert qu'à l'intelligence
locale.

## Ligne de commande

Le binaire `pdf-cli` expose les mêmes outils que l'app :

```sh
cargo run -p pdf-cli -- tools                                       # liste et options
cargo run -p pdf-cli -- rotate --options '{"angle":"90"}' -o sortie/ a.pdf b.pdf
cargo run -p pdf-cli -- run flux.json -o sortie/ *.pdf              # flux de travail
```

## Architecture

```
la_boite_pdf/
├── crates/
│   ├── pdf-core/    moteur : outils, file de tâches, mise en page, PDF/A, PAdES, OCR, numérisation
│   ├── sign-vault/  coffre chiffré des signatures (clé dans le trousseau)
│   └── pdf-cli/     ligne de commande
├── src-tauri/       application Tauri : commandes, composants embarqués, préférences, IA en ligne
├── src/             interface React + TypeScript (écrans, stores, i18n)
├── scripts/         récupération de PDFium, empaquetage, finalisation macOS, docs des outils
└── docs/            architecture, dépendances, études, pages des outils
```

| Brique | Rôle |
|---|---|
| [PDFium](https://pdfium.googlesource.com/pdfium/) via `pdfium-render` | Rendu, texte positionné, réécriture |
| [lopdf](https://github.com/J-F-Liu/lopdf) | Lecture et écriture de la structure PDF |
| [qpdf](https://qpdf.sourceforge.io/) | Chiffrement, déchiffrement, réparation |
| [Tesseract](https://github.com/tesseract-ocr/tesseract) | OCR |
| [LibreOffice](https://www.libreoffice.org/) | Conversions Office → PDF |
| RustCrypto (`cms`, `p12`…) | Signature PAdES |
| `rust_xlsxwriter`, `zip` | Export Excel, Word et PowerPoint |
| React 18, Zustand, Tailwind, i18next | Interface |

Le détail se trouve dans [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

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

La CI (`ci.yml`) exécute ces vérifications sous macOS, Windows et Linux. Elle
valide aussi les PDF/A produits avec veraPDF.

## Publication

`.github/workflows/release.yml` construit la DMG macOS (Apple Silicon), sur un
tag `v*` ou par lancement manuel :

- `scripts/package-sidecars.sh` / `.ps1` préparent les composants embarqués
  et vérifient leurs empreintes ;
- `scripts/mac-finalize.sh` insère LibreOffice, signe, crée la DMG et la fait
  notariser.

Signature et notarisation n'ont lieu que si les secrets correspondants
existent ; leur liste figure en tête du workflow. Les installeurs Windows et
Linux ne sont pas construits pour l'instant, mais leurs scripts sont
conservés.

## Limites connues

- Version 0.1.0 : la DMG n'est ni signée ni notarisée, et seule la version
  Apple Silicon est construite.
- Pas d'installeurs Windows ni Linux publiés.
- La numérisation passe par des photos ou le téléphone. Les scanners
  connectés ne sont pas pris en charge.
- Conversions depuis PDF : les mises en page très complexes (plusieurs
  colonnes mêlées, tableaux imbriqués) peuvent demander des retouches.
- L'intelligence locale nécessite Ollama et un modèle installés séparément.

## Documentation

- [Outils](docs/outils/README.md) : une page par outil, générée par
  `node scripts/gen-tool-docs.mjs`.
- [Architecture](docs/ARCHITECTURE.md)
- [Dépendances et licences](docs/DEPENDENCIES.md)
- [Étude des conversions depuis PDF](docs/etude-conversion-depuis-pdf.md)
- [Évaluation PAdES](docs/pades-evaluation.md)

## Auteur et licence

Conçu et développé par **Jonathan Kablan**
([@Jonathanlight](https://github.com/Jonathanlight)).

Distribué sous licence [MIT](LICENSE). Les composants embarqués (PDFium,
qpdf, Tesseract, LibreOffice, polices Liberation…) gardent leur propre
licence, dont la liste figure dans [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md).
