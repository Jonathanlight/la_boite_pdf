# Étude : convertir un PDF vers Word, PowerPoint, Excel et Markdown

Outils concernés : 17 (PDF → docx), 18 (PDF → pptx), 19 (PDF → xlsx),
21 (PDF → Markdown). Rédigée au J7, avant toute implémentation, comme
demandé dans le cahier des charges.

## Le problème

Un PDF ne contient ni paragraphes, ni titres, ni tableaux : seulement des
caractères posés à des coordonnées, des tracés et des images. Toute
conversion « éditable » doit **reconstruire** la structure. Aucune
approche n'est parfaite ; la question est laquelle se trompe le moins,
reste locale, et respecte nos contraintes de licence.

## Approches comparées

### A. Analyse maison sur PDFium (prototypée)

`pdf_core::layout` (déjà écrit, testé) part du texte positionné de PDFium
et reconstruit : lignes, paragraphes (écarts verticaux, taille, graisse),
titres (tailles supérieures au texte courant, hiérarchisées), listes
(marqueurs typographiques **et** puces dessinées), tableaux à filets
(traits fins et rectangles tracés, y compris dans les XObjects de
formulaire), liens (annotations URI), images, et recolle les paragraphes
coupés par les sauts de page. `pdf_core::markdown` produit le Markdown.

Essais (`cargo run -p pdf-core --features pdfium --example layout_probe`) :

| Document | Pages / taille | Temps | Résultat |
|---|---|---|---|
| Rapport HTML → PDF (WebKit) : titres, gras, liste à puces, tableau 4 × 4, lien | 1 p. | < 0,1 s | **Fidèle** : 3 niveaux de titres, gras, liste, tableau GFM exact. Le lien manque, mais le PDF source n'en contient pas (WebKit ne l'écrit pas). |
| Licence Keynote (Apple), texte juridique multilingue | 2,9 Mo | 0,8 s | **Très bon** : 1 381 Ko de Markdown, sections numérotées 1. à 13. conservées, gras, liens, paragraphes recollés entre pages. Défaut : un sous-point (« A. General ») collé à son titre de section reste fusionné. |
| Remerciements Xcode, long document de licences | 0,56 Mo | 0,3 s | **Bon** : titres de projets en gras, paragraphes, listes à puces. |
| Fixtures synthétiques | — | — | Texte simple restitué. |

Limites connues : lecture en une colonne (une mise en page sur deux
colonnes sera lue ligne par ligne à travers les colonnes), tableaux sans
filets non détectés, en-têtes et pieds de page répétés non retirés, notes
de bas de page non reconnues, PDF scannés vides sans OCR préalable.

Pour chaque format :

- **Markdown** : rendu direct (prototype ci-dessus). Images extraites dans
  un dossier `images/` (ZIP de sortie).
- **Word (docx)** : mêmes blocs écrits en OOXML (styles Titre 1-3,
  listes, tableaux, gras/italique, liens, images). Écriture à la main du
  XML avec la crate `zip` déjà présente : **aucune dépendance nouvelle**.
  Document fluide et vraiment éditable ; la mise en page exacte (polices,
  positions, colonnes) n'est pas reproduite.
- **PowerPoint (pptx)** : une diapositive par page, au format de la page ;
  chaque bloc devient une zone de texte positionnée, les images sont
  placées à leur emplacement. Si la page n'a pas de texte extractible :
  la page rendue en image de fond. OOXML écrit à la main.
- **Excel (xlsx)** : une feuille par tableau détecté (ou par page) ;
  nombres reconnus (« 1 200 », « +12,5 % » → valeurs numériques). Crate
  `rust_xlsxwriter` (MIT OR Apache-2.0, très maintenue) ou XML à la main.
  À ajouter : détection des tableaux **sans** filets par alignement de
  colonnes (demandée par le cahier des charges), absente du prototype.
- **PDF scanné** : OCR préalable (outil OCR existant, Tesseract) quand une
  page n'a pas de texte, puis même chaîne.

Avantages : 100 % local, rapide, aucune licence problématique, un seul
moteur pour les quatre formats, testable sur nos fixtures. Inconvénient :
la qualité dépend de nos heuristiques ; il faudra des fixtures réelles
variées (deux colonnes, tableaux sans filets, factures).

### B. Import PDF de LibreOffice (déjà embarqué)

`soffice --infilter=writer_pdf_import --convert-to docx` et
`impress_pdf_import` pour pptx. Le filtre d'import de LibreOffice passe
par Draw : chaque ligne de texte devient une **zone de texte positionnée**.

- Word : on obtient des cadres flottants, pas du texte fluide ; modifier un
  paragraphe casse la mise en page. Pas de tableaux reconstruits.
- PowerPoint : c'est son meilleur cas (une page = une diapositive, texte
  éditable en place, fidélité visuelle élevée).
- Excel : aucun import PDF vers Calc.

**Non mesuré ici** : LibreOffice n'est installé qu'en CI (décision J5).
Je peux ajouter un essai en CI (conversion des mêmes fichiers, captures)
si tu veux comparer A et B pour PowerPoint.

### C. Outils tiers spécialisés (écartés)

| Outil | Licence | Pourquoi écarté |
|---|---|---|
| pdf2docx | GPL-3.0, dépend de PyMuPDF | PyMuPDF est **AGPL** (interdit sans accord) |
| Marker | GPL-3.0 + licence des modèles restrictive | licence |
| Docling (IBM) | MIT | qualité de structure excellente (modèles de mise en page et de tableaux), mais embarque Python et des modèles de plusieurs centaines de Mo ; à reconsidérer pour J9 (intelligence locale) |
| Tabula | MIT | tableaux seulement, exige Java |
| Poppler (pdftohtml) | GPL-2.0 | licence, et HTML positionné peu exploitable |

## Proposition

1. **Approche A pour les quatre formats** (Markdown, Word, Excel,
   PowerPoint), avec OCR automatique des pages sans texte.
2. Pour **PowerPoint**, A par défaut, et éventuellement un essai B en CI
   avant de trancher : B pourrait être plus fidèle visuellement, A est
   plus cohérent avec les autres formats.
3. Aucune nouvelle dépendance pour Markdown, Word et PowerPoint ;
   `rust_xlsxwriter` pour Excel (ou XML écrit à la main si tu préfères zéro
   dépendance).
4. Dans l'interface, un encart honnête par outil : « La structure
   (paragraphes, titres, tableaux) est reconstruite ; la mise en page
   exacte n'est pas reproduite. Les colonnes multiples et les tableaux sans
   bordures peuvent être mal interprétés. »

## Décisions à trancher

- A pour tout, ou A + B pour PowerPoint (avec essai en CI) ?
- Excel : `rust_xlsxwriter` ou XML à la main ?
- Docling : à garder en réserve pour J9 (option « conversion avancée »
  avec modèle local), ou écarté ?

## Décision (2026-12-02)

- Approche A (analyse maison sur PDFium) pour les quatre formats.
- Excel : `rust_xlsxwriter`.
- Docling : gardé en réserve pour J9 (option de conversion avancée avec
  modèle local).
