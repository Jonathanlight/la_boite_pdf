# Architecture de La Boîte PDF

Application de bureau de traitement de PDF, 100 % locale. Aucun fichier ne
quitte la machine, et aucun appel réseau n'a lieu sans action explicite de
l'utilisateur.

## Vue d'ensemble

```
┌───────────────────────── webview (React) ──────────────────────────┐
│  Écrans d'outils · Visionneuse pdf.js · Calques (signature, édition) │
│  Zustand (état) · i18next (FR/EN)                                    │
└──────────────┬───────────────────────────────▲───────────────────────┘
               │ invoke (commandes)            │ événements « job-event »
┌──────────────▼───────────────────────────────┴───────────────────────┐
│ src-tauri  : commandes, état de l'app, détection des composants,      │
│              lecture par plages pour pdf.js, cycle de vie (purge tmp) │
└──────┬──────────────────────────┬────────────────────────────────────┘
       │                          │
┌──────▼───────────┐     ┌────────▼────────┐      ┌─────────────────────┐
│ crates/pdf-core  │     │ crates/sign-vault│      │ crates/pdf-cli      │
│ outils, file de  │     │ coffre chiffré   │      │ binaire `laboitepdf`│
│ tâches, sorties  │     │ AES-256-GCM +    │      │ (même pdf-core)     │
│ lopdf · PDFium   │     │ trousseau système│      └─────────────────────┘
└──────┬───────────┘     └─────────────────┘
       │ processus séparés
┌──────▼──────────────────────────────────────────┐
│ Composants : qpdf · Tesseract · LibreOffice      │
└─────────────────────────────────────────────────┘
```

`pdf-core` et `sign-vault` ne dépendent pas de Tauri : ils se testent seuls
et sont partagés par l'app et la CLI.

## Contrat d'un outil

```rust
pub trait Tool: Send + Sync + 'static {
    type Options: Serialize + DeserializeOwned + Default + Send + Sync;
    fn meta(&self) -> ToolMeta;                       // id, catégorie, mode, suffixe
    fn validate(&self, options: &Self::Options) -> Result<()>;
    fn run(&self, inputs: &[InputFile], options: &Self::Options,
           ctx: &RunContext<'_>) -> Result<Vec<Produced>>;
}
```

Écart assumé par rapport à la signature `run(inputs, options, progress, cancel)`
du cahier des charges : `progress` et `cancel` sont regroupés dans
`RunContext`, qui fournit aussi `scratch`, le dossier temporaire de
l'exécution. On peut ainsi ajouter un élément de contexte sans modifier
chaque outil.

- **Options en JSON** : `DynTool` (implémenté automatiquement pour chaque
  `Tool`) manipule les options sous forme de `serde_json::Value`. C'est ce
  qu'utilisent la file de tâches, la CLI et, plus tard, les flux de travail.
- **Un outil n'écrit jamais à sa destination finale.** Il écrit dans
  `ctx.scratch` et renvoie des `Produced { path, file_name, warnings }`.
  C'est `output::finalize` qui place le fichier, ce qui garantit des règles
  identiques pour tous les outils :
  - aucun écrasement : on réserve le nom de façon atomique (`create_new`),
    puis on ajoute ` (2)`, ` (3)`… en cas de collision ;
  - un suffixe configurable, nettoyé des séparateurs de chemin ;
  - un dossier de sortie configurable (par défaut, à côté de l'original).
- **Registre** : `pdf_core::tools::registry()` / `find(id)`. L'`id` d'un
  outil sert à la fois de nom de commande CLI, de clé de flux de travail et
  de clé de traduction.

## File de tâches (`pdf_core::jobs`)

Écart assumé : la file vit dans `pdf-core` et non dans `src-tauri`, pour être
testée sans interface et réutilisée par la CLI. `src-tauri` se contente de
relayer les événements à la webview.

- Le pool de threads est un `rayon::ThreadPool`, avec un thread par cœur
  par défaut.
- Le mode `PerFile` exécute une sous-tâche par fichier, en parallèle ;
  l'échec d'un fichier n'arrête pas le lot. Le mode `All` (fusion, par
  exemple) exécute une seule sous-tâche.
- Les événements sont `TaskStarted`, `TaskProgress`, `TaskSucceeded`,
  `TaskFailed { error: { code, message } }` et `JobFinished`.
- L'annulation passe par un `CancelToken` partagé : l'outil appelle
  `ctx.cancel.check()` entre deux unités de travail, et les sous-tâches pas
  encore démarrées ne démarrent pas.
- Les options sont validées *avant* la mise en file : des options invalides
  produisent une erreur immédiate et aucune tâche.
- Le dossier temporaire de chaque sous-tâche est supprimé à la fin de
  celle-ci.

## Erreurs

`pdf_core::Error` porte un `code()` stable (`malformed_pdf`,
`password_required`…), que l'interface traduit, et un message français pour
la CLI et les journaux. Règles :

- aucun `unwrap()` dans le code applicatif : le lint
  `clippy::unwrap_used = deny` est actif sur tout le workspace, et seuls les
  tests l'autorisent ;
- un PDF malformé produit `MalformedPdf`, jamais une panique (testé sur
  `corrupted.pdf` et `not-a-pdf.pdf`) ;
- aucune erreur ne contient de mot de passe.

## Mots de passe de documents

- `Password` efface la mémoire à sa libération (`zeroize`), masque sa valeur
  dans `Debug` et n'implémente pas `Serialize`. Un `InputFile` sérialisé
  (flux de travail exporté, journal) ne peut donc pas contenir de mot de
  passe.
- La CLI lit le mot de passe sur l'entrée standard (`--password-stdin`),
  jamais en argument, car les arguments sont visibles dans `ps`.
- Un test vérifie qu'un mot de passe ne réapparaît ni dans les erreurs, ni
  dans `Debug`, ni dans le JSON, ni dans la sortie de la CLI avec
  `LABOITEPDF_LOG=trace`.

## Fichiers volumineux

- **Visionneuse** : pdf.js lit le fichier par blocs de 1 Mo via la commande
  `read_pdf_range` (avec `disableAutoFetch`), pour qu'un PDF de plusieurs
  centaines de Mo ne soit jamais copié en entier dans la webview. Sous 4 Mo,
  le fichier est lu d'un coup.
- **Traitements** : `lopdf` charge le document entier en mémoire. C'est
  acceptable pour la plupart des outils, mais c'est une limite connue (voir
  « Limites »).
- **Miniatures et visionneuse** : seules les pages visibles sont montées
  (`@tanstack/react-virtual`) et rendues à la demande. Les miniatures sont
  mises en cache (400 au plus, URL blob révoquées à l'éviction), de même que
  les documents ouverts (6 au plus).

## Dossiers temporaires

`TempWorkspace` crée `<cache de l'app>/tmp/laboitepdf-session-XXXX`, qui est
supprimé à la fermeture (`RunEvent::Exit`) ou à la fin d'une commande CLI. Au
démarrage, les dossiers de session orphelins (plantage, arrêt forcé) sont
purgés.

## Coffre des signatures (`sign-vault`)

- La clé maîtresse AES-256 est générée au premier lancement et conservée
  dans le trousseau du système (crate `keyring` : Keychain, Credential
  Manager, Secret Service).
- Disposition sur disque : `index.lbpv` (métadonnées : noms, types, dates,
  ordre) et `items/<uuid>.lbpv` (contenu SVG ou certificat), tous chiffrés.
- Format d'un fichier : `LBPV` | version | nonce de 96 bits | texte chiffré
  + étiquette. L'AAD lie chaque fichier à son identifiant, si bien qu'échanger
  deux fichiers fait échouer le déchiffrement.
- Les écritures sont atomiques (fichier voisin, `fsync`, puis renommage).
  Seules des données déjà chiffrées sont écrites.
- La suppression écrase le fichier par des octets aléatoires avant de le
  retirer. Sur SSD, cela ne garantit pas l'effacement physique ; c'est le
  chiffrement qui protège réellement le contenu.
- Prévu au J1 : verrouillage (Touch ID, Windows Hello, mot de passe),
  export/import chiffré par mot de passe et attributs des signatures.

## Module Signature (J1)

### Format des signatures

Une signature, un paraphe ou un tampon est un **SVG fait uniquement de
chemins remplis** (`<path d>`, en `currentColor`), avec une viewBox serrée.
Les trois modes de création produisent ce format :

- **Dessiner** : `perfect-freehand` transforme les points (pression du
  stylet si elle est disponible, sinon simulée d'après la vitesse) en
  contours remplis ;
- **Taper** : opentype.js convertit le texte en contours, avec 8 polices
  manuscrites embarquées. Une fois créée, la signature ne dépend plus de
  la police ;
- **Importer** : Rust (`pdf_core::vectorize`) normalise l'éclairage (division
  par un flou de grand rayon), applique un seuil d'Otsu réglable et un
  recadrage, puis vectorise avec visioncortex.

`pdf_core::svg` convertit ce sous-ensemble (chemins, groupes, transforms,
`fill-rule`, traits) en opérateurs PDF. Tout autre élément (`<script>`,
`<image>`…) est ignoré, et la taille comme le nombre de segments sont
plafonnés.

### Pose et aplatissement (`tools::sign`)

- Un placement donne la position du coin haut-gauche **en fraction de la
  page affichée**, la taille **en points**, la rotation et les pages
  visées (`page` ou `all` avec exclusions). Ce choix garde une position
  relative identique sur des PDF de formats différents (lots) et une
  taille réelle constante.
- `geometry::page_geometry` calcule la matrice « affiché → espace PDF » à
  partir du CropBox/MediaBox et du `/Rotate` (hérité compris).
- Chaque élément devient un **Form XObject** ; la page reçoit
  `q … Q` autour de son contenu d'origine, puis `q cm /LbpSigN Do Q`. Aucune
  annotation n'est créée : la signature fait partie du contenu de la page.
- Les ressources partagées ou héritées sont copiées sur la page avant
  modification, si bien que les autres pages ne changent pas.
- Les textes (date, nom, texte libre) restent du vrai texte en Helvetica
  (WinAnsi) : ils sont sélectionnables et indexables.
- **Mise à jour incrémentale** : le document est modifié en mémoire, puis
  seuls les objets nouveaux ou changés sont ajoutés après les octets
  d'origine (`IncrementalDocument`). Une signature numérique existante
  couvre toujours ses octets, et un PDF chiffré reste chiffré. Elle est
  proposée par défaut pour un PDF signé ou chiffré.
- Tests : rendu identique au pixel près hors de la zone signée, page
  tournée par héritage, aucune annotation, exclusion de pages, octets
  d'origine conservés, chiffrement préservé.

### Aimantage (`anchors`)

Sont détectés : les champs de signature AcroForm (via lopdf), les traits
horizontaux dessinés (objets « path » de PDFium) ou tapés (`_____`), et
les libellés (« Signature », « Lu et approuvé », « Bon pour accord »…).
L'interface aimante l'élément à moins de 12 pt : il repose sur un trait,
s'ajuste dans un champ ou se place sous un libellé. `Alt` désactive
l'aimantage.

### Bibliothèque et verrouillage

| Mode | Où est la clé maîtresse | Sans action de l'utilisateur |
|---|---|---|
| Aucun | trousseau du système | coffre lisible par l'app |
| Mot de passe | seulement chiffrée par Argon2id(mot de passe) dans `lock.json` | **illisible**, même pour l'app |
| Touch ID / Windows Hello | trousseau + copie chiffrée par mot de passe (recours) | libérée après authentification du système |

Le mode biométrique est un contrôle de présence fourni par le système (via
robius-authentication) : il ne protège pas d'un logiciel malveillant qui
s'exécuterait sous la session de l'utilisateur. Le mode mot de passe, lui,
est cryptographique. Le verrouillage automatique libère le coffre, ce qui
efface la clé de la mémoire, après la durée d'inactivité choisie. Sous
Linux, le mode biométrique n'est pas proposé, la prise en charge de polkit
par la crate étant incomplète.

L'export (`.lbpvault`) est chiffré par Argon2id(mot de passe) avec
AES-256-GCM. L'import ajoute les éléments avec de nouveaux identifiants.

### Liste blanche des fichiers

`src-tauri/src/grants.rs` : l'interface ne peut lire ou traiter que des
chemins choisis dans un dialogue natif (`pick_files`, `pick_folder`,
`pick_save_path`), déposés dans la fenêtre (autorisés par le gestionnaire
`WindowEvent::DragDrop` avant que l'interface ne les reçoive), produits par
une tâche ou présents dans les fichiers récents. Les chemins sont
canonicalisés, ce qui empêche de contourner la liste par `..` ou par un
lien symbolique.

## Signature par certificat (J2)

Le module `pdf_core::pades` (fonctionnalité `pades`) s'appuie sur la pile
RustCrypto stable (der 0.7). Les raisons de ce choix sont dans
`docs/pades-evaluation.md`.

- **Identité** (`identity.rs`) : lecture des `.p12`/`.pfx`, avec
  vérification du MAC (c'est elle qui détecte un mauvais mot de passe).
  Chiffrements pris en charge : PBES2/AES, PBE PKCS#12 3DES et RC2. Clés
  RSA, ECDSA P-256 et P-384.
- **CMS** (`cms_sig.rs`) : SignedData détaché construit avec `cms`, plus
  l'attribut ESS `signing-certificate-v2`, écrit à la main. Aucun
  `signing-time` dans les attributs signés : PAdES place la date dans `/M`.
- **PDF** (`pdf.rs`) : champ de signature et dictionnaire `/Sig`
  (`ETSI.CAdES.detached`), en mise à jour incrémentale. On réserve 24 Ko
  pour `/Contents`, on calcule l'empreinte des deux plages de `/ByteRange`,
  puis on insère le CMS sans changer la longueur du fichier. L'apparence
  visible est dessinée dans le contenu de la page, comme une signature
  visuelle, et couverte par la signature ; le widget en délimite la zone.
- **Vérification** : retrouve chaque champ signé, vérifie l'empreinte et la
  signature cryptographique, indique si la signature couvre tout le
  fichier et si le certificat était valide à la date déclarée. Elle est
  faite **hors ligne** : ni chaîne de confiance, ni horodatage, ni
  révocation.
- **Certificat de test** (`selfsigned.rs`) : ECDSA P-256 auto-signé, avec la
  mention « certificat de TEST sans valeur de confiance » dans le sujet. La
  clé est chiffrée en PBES2 (PBKDF2-SHA256, 600 000 itérations, AES-256).
- **Stockage** : un certificat est un élément `certificate` du coffre. Il
  est conservé tel qu'il a été importé (`.p12` toujours protégé par son
  mot de passe) ou en PKCS#8 chiffré, dans le coffre lui-même chiffré. Le
  mot de passe du certificat est demandé à chaque signature et n'est
  jamais conservé. `vault_get` refuse de renvoyer un certificat à
  l'interface.
- **Validation tierce** : en CI (Linux), pyHanko valide les PDF produits à
  partir des trois `.p12` de test, et doit conclure « VALID » et
  « covers the entire file ».

Limites : un PDF chiffré doit être déverrouillé avant une signature par
certificat (lopdf chiffrerait aussi `/Contents`). PAdES B-T et la
révocation ne sont pas faits (réseau).

## Organiser (J3)

Les outils Fusionner, Diviser et Organiser reposent sur `assemble.rs`. À
partir de sources et d'un plan de pages (page k de la source i, rotation
supplémentaire, ou page blanche), il construit un nouveau document :

- les objets des sources sont renumérotés, puis réunis ;
- chaque page du plan est une **copie** de la page source, avec ses
  attributs hérités (Resources, MediaBox, CropBox, Rotate) rendus
  explicites : une page peut donc être dupliquée ;
- les liens internes et les actions GoTo sont redirigés vers les nouvelles
  pages ; un lien vers une page retirée est supprimé ;
- les signets d'origine sont reconstruits (fusion : un signet par fichier,
  avec ses signets d'origine en dessous) ;
- les champs de formulaire ne sont conservés que si leur source est reprise
  entière et dans l'ordre ; sinon, leurs widgets sont retirés ;
- **élagage et renumérotation** : une page extraite d'un PDF de 500 pages
  pèse moins de 4 Ko (testé).

Les autres outils de J3 :

- **Numéros de pages** et Signer ajoutent du contenu via `content.rs`
  (ressources copiées sur la page, contenu d'origine isolé par `q … Q`).
  Le texte utilise les polices standard PDF (Helvetica, Times, Courier,
  gras). Leurs largeurs (`metrics.rs`, générées par
  `scripts/gen-font-metrics.mjs` à partir des métriques reprises par
  pdf.js) permettent d'aligner exactement au centre ou à droite.
- **Rogner** règle la `/CropBox`, dans le sens de lecture de la page,
  rotation comprise. Le contenu masqué reste dans le fichier ; l'interface
  le dit et renvoie vers Censurer. La détection automatique des marges
  passe par un rendu PDFium (`raster::content_box`).
- **ZIP** : `OutputSettings.zip` regroupe en une archive les fichiers
  produits par un même document (Diviser).

Performance mesurée en version optimisée : fusion de 100 PDF de 10 pages en
0,22 s (objectif : moins de 5 s).

## Optimiser et sécuriser (J4)

- **qpdf** (`pdf_core::qpdf`) s'exécute en processus séparé. Tous les
  arguments, mots de passe compris, passent par l'entrée standard
  (`qpdf @-`) : rien n'apparaît dans `ps`. Le chemin vient de la détection
  des composants au démarrage (`qpdf::set_path`).
- **Compresser** : trois niveaux.
  - Déduplication des flux identiques (SHA-256 du dictionnaire et du
    contenu).
  - Recodage JPEG des images RVB ou grises 8 bits (mozjpeg), avec réduction
    au-delà de 1 200, 2 000 ou 3 000 px selon le niveau. Une image n'est
    remplacée que si le gain dépasse 5 %.
  - Retrait des miniatures et des objets inutilisés.
  - Passe qpdf : flux d'objets et recompression Flate niveau 9.
  - Un résultat plus gros que l'original n'est jamais rendu : on produit
    une copie, avec l'avertissement `already_optimized`.
  - Le rapport indique la taille avant/après et le gain.
  - Le sous-ensemble de polices n'est pas fait (limite annoncée dans
    l'interface).
- **Réparer** : qpdf reconstruit la table xref. Le rapport indique si le
  fichier s'ouvrait déjà, le nombre de pages avant (lecture stricte) et
  après, et les messages de qpdf.
- **Protéger** : AES-256 avec les permissions choisies. Sans mot de passe
  propriétaire, on en tire un au hasard, pour que personne ne puisse lever
  les restrictions. Les mots de passe ne sont jamais sérialisés
  (`skip_serializing`).
- **Déverrouiller** : exige le mot de passe, sans force brute ni
  contournement. Un PDF dont le mot de passe d'ouverture est vide se
  déverrouille sans mot de passe.
- **Filigrane** : texte (polices standard, métriques exactes) ou image
  (JPEG transmis tel quel, PNG avec masque alpha). Une fois ou en
  mosaïque, avec opacité (ExtGState), rotation, plage de pages, au-dessus
  ou au-dessous du contenu. Le chemin de l'image est une option : la
  couche Tauri le vérifie avec la liste blanche (`ToolMeta::path_options`).
- **Protection conservée** : quand un outil réécrit un PDF protégé, la file
  de tâches le rechiffre avec le même mot de passe et les mêmes
  permissions (`/P` d'origine). L'option `keep_protection` est activée par
  défaut et désactivable dans l'interface. Cela remplace l'avertissement
  `output_not_encrypted` des jalons précédents.
- **Rapports** : `Produced.report` (JSON) remonte dans `TaskSucceeded` et
  s'affiche dans le suivi des tâches.

## Convertir vers PDF et OCR (J5)

- **Images → PDF** (`tools/images_to_pdf.rs`) : JPG, PNG, WebP, TIFF ;
  HEIC via `sips` sous macOS seulement. Les JPEG RVB ou gris sont intégrés
  sans recodage (DCTDecode), sauf rotation EXIF : l'image est alors
  redressée. Transparence conservée (SMask). Formats A4, Letter ou
  ajusté à l'image (96 ppp), orientation automatique, marges, un PDF par
  image ou un seul.
- **Office → PDF** (`tools/office.rs`) : `soffice --headless --convert-to
  pdf`, avec un profil LibreOffice jetable dans le dossier de travail
  (aucune interférence avec l'installation de l'utilisateur). Délai
  maximal de 240 s et annulation possible (`sidecar::wait`).
- **OCR** (`tools/ocr.rs`, fonctionnalité `pdfium`) : chaque page est
  rendue à 300 ppp (PDFium), Tesseract produit un PDF « texte seul »
  (`textonly_pdf=1`), et ce calque est importé comme Form XObject, aligné
  sur la page d'origine (rotation comprise). Le contenu d'origine n'est
  pas rastérisé. Les pages qui ont déjà du texte sont ignorées (option).
  Export texte brut en option. Les données `tessdata` embarquées sont
  prises en compte via `TESSDATA_PREFIX`.
- **HTML → PDF** (`src-tauri/src/html.rs`) : fenêtre cachée, sans aucune
  permission Tauri, qui charge un fichier local ou une URL (réseau
  seulement au clic sur Convertir). On attend le chargement, on injecte
  une règle `@page` et, en option, le masquage des bandeaux, puis :
  - macOS : `WKWebView.createPDF` produit une longue page, découpée par
    `pdf_core::paginate` (contenu vectoriel, découpage par tranches) ;
    **testé** par l'auto-test `LABOITEPDF_SELFTEST_HTML` (versions de
    développement) ;
  - Windows : `ICoreWebView2_7::PrintToPdf` (format via `@page`) ;
  - Linux : `webkit2gtk::PrintOperation` vers un fichier.
  Les variantes Windows et Linux sont **compilées en CI mais pas encore
  testées à l'exécution**. Le code `unsafe` (appels natifs) est confiné à
  ce module : le lint du workspace est passé de `forbid` à `deny` pour le
  permettre là seulement.
- **Composants externes** : `pdf_core::sidecar` localise LibreOffice et
  Tesseract (chemin de l'app, variable d'environnement, PATH, emplacements
  usuels). L'interface désactive un outil dont le composant manque, avec
  une explication.
- **CI** : LibreOffice et Tesseract (fra, eng) sont installés sous Linux,
  et les tests correspondants y sont obligatoires (`LABOITEPDF_REQUIRE_*`).
  Ils sont ignorés sur les postes qui n'ont pas ces composants.

## Éditer, formulaires et censure (J6)

- **Modifier** (`tools::sign::Edit`, outil `edit`, suffixe `_modifie`) :
  même moteur que la signature visuelle. Les calques de l'éditeur (texte,
  image, rectangle, ellipse, ligne, flèche, main levée, surlignage) sont
  des `Placement` aplatis dans le contenu des pages, dans l'ordre
  d'empilement. Contenus ajoutés à `sign::Content` :
  - `TextBox` : texte multiligne coupé à la largeur du bloc, polices
    standard (Helvetica, Times, Courier ; gras, italique), alignement.
    Texte réel et sélectionnable, encodé en WinAnsi : les caractères hors
    de ce jeu deviennent « ? » (pas d'incorporation de police) ;
  - `Image` : PNG, JPEG, WebP (JPEG intégré sans recodage) ;
  - `Svg { keep_colors }` : chaque tracé garde ses couleurs. Le lecteur
    SVG accepte maintenant `rect`, `circle`, `ellipse`, `line`,
    `polyline`, `polygon` et les extrémités arrondies.
  `Placement` gagne `opacity` et `multiply` (ExtGState `ca`/`CA` et
  `BM /Multiply` : le surlignage laisse lire le texte dessous). Le texte
  d'origine du PDF n'est pas modifiable : on ajoute par-dessus.
- **Chemins dans les options** : `path_options` accepte le joker `*`
  (`placements.*.content.path`). Chaque chemin d'image est vérifié par la
  liste blanche, y compris dans l'apparence d'une signature PAdES.
- **Formulaires** (`forms.rs`, outil `forms`) : liste des champs (nom
  complet, type, rectangle en fractions de la page affichée, valeur,
  choix), création (texte, date, case, radio groupés par nom, liste
  déroulante, signature), remplissage avec génération des apparences
  (Helv, ZapfDingbats), signatures de la bibliothèque posées dans les
  champs de signature, aplatissement. L'ordre d'exécution est : créer,
  remplir, poser, aplatir ; un même passage peut donc créer et remplir.
  La détection propose des champs texte au-dessus des traits horizontaux
  et des cases sur les petits carrés (`anchors`, type `Square`).
- **Censurer** (`tools/redact.rs`, fonctionnalité `pdfium`) : les zones
  viennent du tracé ou de la recherche (`find_redactions` : texte,
  expression régulière, e-mail, téléphone, IBAN, sur les caractères
  extraits par PDFium). Seules les pages concernées sont traitées : rendu
  à 200 ppp, pixels des zones noircis, contenu de la page **remplacé** par
  cette image JPEG, puis le texte hors zones est reposé en texte invisible
  (la page reste cherchable). Les annotations et les champs de ces pages
  sont retirés, les objets orphelins supprimés (`prune_objects` puis
  `renumber_objects`). En option, le nettoyage retire Info, XMP, pièces
  jointes, scripts et actions d'ouverture. Les tests vérifient que le
  texte censuré est absent du fichier, y compris des flux décompressés.
  Limites : les pages censurées deviennent des images (taille, netteté) ;
  les signets et les annotations des autres pages ne sont pas modifiés.

## Comparer, PDF/A, PDF → images (J7)

- **Texte positionné** (`textlayer`, PDFium) : caractères avec rectangle
  affiché, taille, police, gras, italique. Partagé par la censure, la
  comparaison et l'analyse de mise en page.
- **Comparer** (`tools/compare.rs`) : mots des deux documents, différences
  par `similar` (Patience, délai maximal de 20 s, résultat marqué
  « approché » au-delà), zones sur chaque version. Écran côte à côte
  (défilement synchronisé, surlignage), superposition calculée au pixel
  dans l'interface (vert : nouveau, rouge : ancien), liste navigable.
  Rapport PDF : pages de synthèse puis nouvelle version surlignée.
- **PDF → images** (`tools/pdf_to_images.rs`) : rendu par page (PNG ou
  JPEG, 36 à 600 ppp, 12 000 px au plus) ou extraction des images
  incorporées (XObjects de formulaire compris), dédoublonnées par
  empreinte.
- **PDF/A** (`pdfa/`, outil `pdf_to_pdfa`) : niveaux 1b, 2b, 3b. Polices
  simples non incorporées remplacées par les Liberation (TrueType, largeurs
  recalculées) ; profil sRGB v2 généré dans le code ; XMP non compressé
  synchronisé avec /Info (clés non standard retirées) ; table xref
  classique ; nettoyage des scripts, actions, pièces jointes (1b, 2b),
  annotations sans apparence, interpolation, fonctions de transfert, LZW,
  XFA. Un contrôle interne bloque la sortie si un point reste non conforme
  (transparence, calques ou JPEG 2000 en 1b, CMJN, polices à symboles).
  La CI valide les sorties de test avec veraPDF 1.30.3.
- **Mise en page** (`layout`) : lignes, paragraphes, titres (tailles),
  listes (marqueurs et puces dessinées), tableaux à filets (y compris dans
  les XObjects de formulaire) et sans filets (alignement de colonnes),
  lecture sur deux colonnes (zone délimitée par la gouttière), liens,
  images, paragraphes recollés entre pages. Choix et mesures :
  `docs/etude-conversion-depuis-pdf.md`.
- **PDF → Markdown, Word, PowerPoint, Excel** (`tools/from_pdf/`) : OCR
  préalable des pages sans texte si Tesseract est présent ; Markdown
  (ZIP avec `images/` s'il y en a) ; docx et pptx en OOXML écrit à la
  main ; xlsx avec `rust_xlsxwriter` (une feuille par tableau, nombres et
  pourcentages reconnus). La CI rouvre chaque fichier produit avec
  LibreOffice. Limites : mise en page exacte, polices, dessins vectoriels
  et plus de deux colonnes non reproduits.

## Flux, numérisation, intégration système (J8)

- **Flux de travail** (`pdf_core::workflow`) : un flux est l'outil
  `workflow` (options : nom et étapes `{tool, options}`). Les fichiers
  produits par une étape deviennent les entrées de la suivante ; une étape
  « tous ensemble » (fusion) réunit le lot, et le flux entier est alors
  traité d'un bloc (`jobs` lit `workflow::input_mode`). Validation : outils
  connus, options valides, pas de flux imbriqué, pas d'entrée non PDF après
  la première étape. Format exporté versionné (`version: 1`).
  CLI : `laboitepdf run flux.json [-o dossier] fichiers…`.
- **Flux dans l'app** (`src-tauri/src/workflows.rs`) : flux nommés dans
  `workflows.json`, import et export JSON, dossiers surveillés (scrutation
  toutes les 3 s, fichier traité une fois stable, résultats dans
  `traités/`, fichiers déjà présents ignorés). Chaque étape passe la liste
  blanche de son outil (`path_options`). **Signer** dans un flux :
  `Content::Vault { item, color }`, une référence à la bibliothèque,
  résolue en mémoire au lancement (bibliothèque déverrouillée exigée) ;
  aucun SVG n'est écrit dans les flux. Un flux qui signe ne peut pas
  surveiller de dossier. Nouvelles cibles de page : première, dernière.
- **Numériser** (`pdf_core::scan`, outil `scan`) : recadrage sur la feuille
  (Otsu puis plus grande zone claire), redressement (profils de projection,
  ±10°), couleur, gris ou noir et blanc (seuil adaptatif sur images
  intégrales), puis PDF. Mode « depuis le mobile » (`mobile.rs`) : serveur
  HTTP minimal écrit à la main, sur l'adresse du réseau local, URL avec
  jeton de 128 bits, images seulement (octets d'en-tête), 30 Mo par
  fichier, 300 fichiers, arrêt à la fermeture ou après 30 min ; QR code
  (`qrcodegen`). Sert aussi à photographier une signature papier.
  Non pris en charge : scanners connectés (TWAIN, WIA, SANE,
  ImageCapture) et correction de perspective.
- **Intégration système** (`launch.rs`) : association `.pdf`,
  « Ouvrir avec », dépôt sur l'icône (macOS : `RunEvent::Opened`),
  instance unique (`tauri-plugin-single-instance`) qui transmet les
  fichiers des lancements suivants, actions rapides `--action outil`
  (liste fermée). Menus : `.desktop` Linux (actions), menu contextuel de
  l'Explorateur Windows (hooks NSIS, HKCU). Préférences persistantes
  (`prefs.rs`) : dossier de sortie par défaut, langue.

## Intelligence locale, paquets, mises à jour (J9)

- **Résumer, Traduire** (`tools/intelligence.rs`, client `llm.rs`) :
  Ollama sur 127.0.0.1 uniquement (HTTP écrit à la main, réponses
  découpées gérées). Désactivés par défaut : la préférence
  `intelligence` est vérifiée côté Rust (outil seul ou étape d'un flux),
  et Ollama n'est interrogé qu'à l'ouverture de l'outil. Résumé : texte
  reconstruit, découpé (≈ 9 000 caractères), résumé de chaque morceau puis
  synthèse. Traduction : segments d'une page envoyés ensemble (marqueurs
  `<<n>>`, repli bloc par bloc), objets texte d'origine retirés (PDFium),
  traduction réécrite à sa place en Liberation Sans, taille réduite
  jusqu'à 40 % pour tenir ; texte imbriqué dans un XObject : fond blanc
  puis traduction (avertissement).
- **Paquets** (`.github/workflows/release.yml`) : macOS arm64 (DMG)
  seulement, depuis le 2026-12-03 (Windows et Linux : scripts conservés,
  non construits en CI ; derniers essais : doublon de ressource signalé
  par WiX et par le bundler rpm de Tauri, non résolu). Composants
  embarqués préparés par `scripts/package-sidecars.*` (empreintes
  SHA-256) : PDFium, qpdf 12.4.2 (binaires officiels), Tesseract 5 +
  tessdata_fast eng/fra/osd (UB Mannheim sous Windows ; Homebrew rendu
  autonome sous macOS ; paquets de la distribution avec bibliothèques
  copiées sous Linux), LibreOffice 26.2.7 (images officielles). Sous macOS,
  LibreOffice.app est insérée après la construction (`ditto`, signature de
  The Document Foundation conservée), puis l'app est signée et la DMG
  notarisée si les identifiants Apple sont fournis.
- **Mises à jour** (`updates.rs`, `tauri-plugin-updater`) : le module
  n'est activé que dans les paquets construits avec une clé publique.
  Aucune recherche par défaut : au démarrage seulement si l'utilisateur
  l'a activée, sinon sur clic. Paquets signés (clé minisign de Tauri),
  manifeste `latest.json` généré à la publication.
- **Documentation** : une page par outil dans `docs/outils/`, générée à
  partir de la CLI (`scripts/gen-tool-docs.mjs`). « À propos » liste les
  composants et leurs licences ; les textes complets sont installés.

## Composants externes

Ils sont détectés au démarrage (`src-tauri/src/sidecars.rs`), d'abord dans
`<ressources>/sidecars/<id>/`, puis dans le PATH, puis dans les emplacements
usuels. Un composant absent désactive les outils qui en dépendent, avec une
explication. La décision du 2026-12-02 est de **tout embarquer**
(LibreOffice, Tesseract, qpdf, PDFium) dans les installeurs ; le packaging
correspondant arrive au J9.

PDFium est chargé dynamiquement (`pdf_core::raster`, fonctionnalité
`pdfium`), dans cet ordre : ressources de l'app, `LABOITEPDF_PDFIUM_DIR`,
dossier de l'exécutable, puis `vendor/pdfium/` (développement, via
`scripts/fetch-pdfium.sh`).

## Noms

| Élément | Valeur |
|---|---|
| Nom affiché | La Boîte PDF |
| Identifiant de bundle | `com.jonathanlight.laboitepdf` |
| CLI | `laboitepdf` (crate `pdf-cli`) |
| Binaire interne de l'app | `laboitepdf-app` : deux binaires d'un même workspace ne peuvent pas porter le même nom ; ce nom n'est pas visible par l'utilisateur, l'app s'affiche « La Boîte PDF » |

## Sécurité de la webview

La CSP est stricte : `default-src 'self'`, sans aucune origine distante, et
`'wasm-unsafe-eval'` seulement pour les décodeurs d'images de pdf.js.
L'option `isEvalSupported` de pdf.js est désactivée. Les ressources de
pdf.js (polices standard, CMaps, WASM, profils ICC) sont copiées dans
`public/pdfjs` au moment du build. Les permissions Tauri se limitent aux
dialogues ouvrir/enregistrer et à « Afficher dans le dossier ».

`read_pdf_range` n'accepte que des chemins `.pdf` autorisés par la liste
blanche, par blocs de 8 Mo au plus.

## Tests

| Niveau | Où | Contenu |
|---|---|---|
| Unitaires | `crates/*/src` | plages de pages, sorties, crypto, mots de passe |
| Intégration cœur | `crates/pdf-core/tests/core.rs` | chiffré, corrompu, rotation héritée, file de tâches (isolation des erreurs, pas d'écrasement, purge) |
| Visuel | `crates/pdf-core/tests/pdfium.rs` | rendu PDFium avant/après, comparaison au pixel près |
| Coffre | `crates/sign-vault/tests/` | rien en clair sur le disque, illisible sans clé, fichiers échangés rejetés, verrouillage par mot de passe, export/import |
| Organiser | `crates/pdf-core/tests/organize.rs` | fusion (ordre, rotation, signets, formulaire), tous les modes de division, élagage, organisation, numéros (texte et position), rognage, détection des marges, qpdf --check |
| Optimiser / sécuriser | `crates/pdf-core/tests/optimize.rs` | compression (gain, déduplication, niveaux ordonnés, jamais plus gros), protection et déverrouillage, protection propriétaire seule, réparation d'un fichier sans xref, protection conservée par la file, filigrane texte translucide et image en mosaïque |
| Conversion | `crates/pdf-core/tests/convert.rs` + `paginate` | images (mise en page, JPEG sans recodage, alpha), Word/Excel/PowerPoint via LibreOffice (CI Linux), OCR d'un scan avec texte retrouvé (CI Linux), découpage d'une page web |
| PAdES | `crates/pdf-core/tests/pades.rs` + pyHanko en CI | PKCS#12 modernes et anciens, mauvais mot de passe, signature RSA/ECDSA vérifiée, altération d'un octet détectée, ajout postérieur détecté, double signature, apparence visible, certificat de test |
| Signature | `crates/pdf-core/tests/sign.rs` | aplatissement, pixels inchangés hors zone, rotation, incrémental, chiffrement |
| CLI | `crates/pdf-cli/tests/cli.rs` | vrai binaire, `qpdf --check` sur les sorties, mot de passe jamais affiché |
| Front | `src/**/*.test.ts` | réducteur de la file de tâches |

## Interface

- Écrans : accueil (catalogue filtrable et recherche ⌘K), écran d'outil
  commun (dépôt, fichiers, aperçu, réglages, sortie, tâches) et ouverture
  d'un PDF (point d'entrée de « Signer »).
- Thèmes clair et sombre définis par des jetons CSS : le thème suit le
  système, ou un choix forcé enregistré dans les préférences.
- Les PDF protégés déclenchent une modale `<dialog>` (focus piégé, Échap).
  Le mot de passe reste en mémoire pour la session et n'est jamais
  persisté.
- Les outils pas encore implémentés apparaissent grisés, avec leur jalon.

En CI, `LABOITEPDF_REQUIRE_PDFIUM=1` et `LABOITEPDF_REQUIRE_QPDF=1` font
échouer les tests si PDFium ou qpdf manquent, au lieu de les ignorer.

## Limites connues (J0)

- `lopdf` charge le document entier en mémoire. Pour des PDF de plusieurs
  Go, il faudra un traitement en flux (via qpdf ou PDFium selon l'outil),
  à évaluer au J3 avec les mesures de performance.

## Jalons

J0 squelette · J1 signature visuelle · J2 signature par certificat ·
J3 organiser · J4 optimiser et sécuriser · J5 convertir vers PDF et OCR ·
J6 éditeur, formulaires, censure · J7 comparer, PDF/A, PDF → images,
Markdown et Office · J8 flux de travail, CLI, numérisation, intégration
système · J9 intelligence locale (Ollama), paquets, signature de code, doc ·
**J10 connecteurs d'IA en ligne** (ajouté le 2026-12-02).

### J10 — connecteurs d'IA en ligne (réalisé)

Tâches d'écriture sur le texte d'un PDF : améliorer, corriger
(orthographe, grammaire), rédiger ou reformuler, résumer, traduire.
Fournisseurs visés : Anthropic (Claude), Google (Gemini), OpenAI
(ChatGPT), Alibaba (Qwen), Mistral, DeepSeek, et tout service compatible
avec l'API OpenAI (adresse configurable).

C'est la seule exception voulue au principe « aucun fichier ne quitte la
machine ». Garde-fous :

- désactivé par défaut, activé fournisseur par fournisseur ;
- clés d'API fournies par l'utilisateur, rangées dans le trousseau
  système (comme la clé du coffre), jamais écrites en clair ni
  journalisées ;
- aucun envoi sans action explicite ; avant chaque envoi, l'interface
  montre le fournisseur, le modèle et l'extrait exact transmis (pas le
  fichier entier par défaut) ;
- le modèle local (J9) reste proposé en premier quand il est présent ;
- les réponses sont des propositions : l'utilisateur les relit et les
  applique (calques de l'éditeur ou export), jamais d'écriture
  automatique dans le PDF.

Réalisation : `src-tauri/src/cloud_ai.rs` (reqwest + rustls, vérification
des certificats par le système). Configuration des fournisseurs dans
`ai-providers.json` (sans clé), clés dans le trousseau (service
`com.jonathanlight.laboitepdf.ai`). `ai_preview` construit la requête
exacte sans connexion ; `ai_run` l'envoie (HTTPS obligatoire, sauf vers
cet ordinateur), journal limité au fournisseur et à la taille. Formats :
Messages API (Anthropic), `generateContent` (Gemini), `chat/completions`
(OpenAI, Qwen, Mistral, DeepSeek, service compatible). Écran Assistant :
blocs du PDF (`page_blocks`) ou texte libre ; résultat modifiable,
copiable, enregistrable, ou appliqué à une copie du PDF par l'outil local
`rewrite` (un paragraphe par bloc, même moteur que la traduction).
