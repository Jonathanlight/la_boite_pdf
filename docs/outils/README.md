# Outils

Une page par outil. Les options par défaut sont celles du code (`laboitepdf tools`).

- [Faire pivoter](rotate.md) — Fait pivoter des pages de 90°, 180° ou 270° : tout le document, pages paires ou impaires, portrait ou paysage, ou une sélection (`1-3, 5, 8-`).
- [Signer](sign.md) — Pose des signatures visuelles (dessin, texte, image vectorisée), paraphes, dates, mentions et cases, aplatis dans le contenu des pages.
- [Modifier](edit.md) — Ajoute des calques : texte multiligne, images, rectangles, ellipses, lignes, flèches, dessin à main levée, surlignage.
- [Fusionner](merge.md) — Réunit plusieurs PDF en un, dans l'ordre choisi, avec rotation par fichier et conservation des signets (option)..
- [Diviser](split.md) — Découpe par plages, par paquets de N pages, par pages choisies, une page par fichier, ou par taille maximale ; option pour réunir les plages extraites..
- [Organiser](organize.md) — Réordonne, supprime, fait pivoter, duplique des pages, insère des pages blanches ou celles d'un autre PDF (écran dédié)..
- [Numéros de pages](page_numbers.md) — Ajoute des numéros : 9 positions, marges, première page et numéro de départ, plage, format (`{n}`, `Page {n} sur {total}`, texte libre), police, taille, couleur, pages en vis-à-vis..
- [Rogner](crop.md) — Rogne par marges numériques ou par zone tracée, sur une page ou toutes, avec détection automatique des marges..
- [Compresser](compress.md) — Trois niveaux : rééchantillonnage et recodage JPEG des images, suppression des objets inutilisés, compression des flux.
- [Réparer](repair.md) — Reconstruit la table des objets et récupère ce qui peut l'être (qpdf), avec un rapport..
- [Protéger](protect.md) — Mot de passe d'ouverture et/ou propriétaire, chiffrement AES-256, permissions (impression, copie, modification)..
- [Déverrouiller](unlock.md) — Retire la protection d'un PDF dont vous fournissez le mot de passe..
- [Filigrane](watermark.md) — Texte ou image, 9 positions ou mosaïque, opacité, rotation, police, taille, couleur, plage de pages, au-dessus ou au-dessous du contenu..
- [Images → PDF](images_to_pdf.md) — JPG, PNG, WebP, TIFF (HEIC sous macOS) vers PDF : format A4, Letter ou ajusté, orientation, marges, un PDF par image ou un seul.
- [Formulaires](forms.md) — Remplit les champs existants, en crée (texte, date, case, radio, listes, signature), détecte des champs sur les traits et les cases, pose une signature de la bibliothèque dans un champ de signature, aplatit..
- [Word → PDF](word_to_pdf.md) — Convertit doc, docx, odt, rtf avec LibreOffice (embarqué, profil temporaire)..
- [PowerPoint → PDF](powerpoint_to_pdf.md) — Convertit ppt, pptx, odp avec LibreOffice..
- [Excel → PDF](excel_to_pdf.md) — Convertit xls, xlsx, ods, csv avec LibreOffice..
- [PDF → PDF/A](pdf_to_pdfa.md) — Archivage longue durée, niveaux 1b, 2b, 3b : polices incorporées (Liberation), profil sRGB, métadonnées XMP, retrait des éléments interdits.
- [Numériser](scan.md) — Photos ou images de documents → PDF : recadrage sur la feuille, redressement (±10°), couleur / gris / noir et blanc.
- [Flux de travail](workflow.md) — Enchaîne des outils ; les fichiers produits par une étape passent à la suivante.
- [OCR](ocr.md) — Rend un PDF numérisé indexable : calque de texte invisible aligné, langues au choix, export texte brut.
- [Censurer](redact.md) — Zones tracées ou recherche (texte, expression régulière, e-mails, téléphones, IBAN).
- [Comparer](compare.md) — Deux PDF côte à côte (défilement synchronisé) ou superposés au pixel ; différences de texte (ajouts, suppressions, modifications) listées et surlignées ; rapport PDF..
- [PDF → images](pdf_to_images.md) — Une image PNG ou JPEG par page (36 à 600 ppp), ou extraction des images incorporées (une seule fois chacune)..
- [PDF → Markdown](pdf_to_markdown.md) — Titres, paragraphes, listes, tableaux (avec ou sans bordures), liens et images (dossier `images/` dans un ZIP).
- [PDF → Word](pdf_to_word.md) — Document Word modifiable : styles de titres, paragraphes, listes, tableaux, liens, images..
- [PDF → PowerPoint](pdf_to_powerpoint.md) — Une diapositive par page, texte modifiable à son emplacement, images placées ; page sans texte en image de fond..
- [PDF → Excel](pdf_to_excel.md) — Une feuille par tableau détecté (avec ou sans bordures), nombres et pourcentages reconnus (formats français et anglais)..
- [Résumer](summarize.md) — Résumé court, détaillé ou points clés, par un modèle installé sur cet ordinateur (Ollama).
- [Traduire](translate.md) — Traduit chaque bloc de texte et le réécrit à sa place (taille ajustée), avec un modèle local (Ollama).
- [Remplacer du texte](rewrite.md) — Remplace le texte de blocs choisis par un nouveau texte, à sa place (taille ajustée).
- [HTML → PDF](html_to_pdf.md) — Convertit une page web ou un fichier HTML local.
- [Assistant IA](assistant.md) — Améliorer, corriger, rédiger, traduire avec un modèle local ou un service en ligne.
