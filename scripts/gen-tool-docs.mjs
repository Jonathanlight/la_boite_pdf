// Génère docs/outils/<outil>.md : description, usage dans l'app et en CLI,
// options par défaut (lues dans la CLI, donc toujours à jour) et limites.
// Usage : node scripts/gen-tool-docs.mjs   (après cargo build -p pdf-cli)
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const bin = join(root, "target", "debug", process.platform === "win32" ? "laboitepdf.exe" : "laboitepdf");
const tools = execFileSync(bin, ["--json", "tools"], { encoding: "utf8" })
  .trim()
  .split("\n")
  .map((l) => JSON.parse(l));

/** [titre, description, limites] */
const TEXT = {
  rotate: ["Faire pivoter", "Fait pivoter des pages de 90°, 180° ou 270° : tout le document, pages paires ou impaires, portrait ou paysage, ou une sélection (`1-3, 5, 8-`). La rotation est enregistrée dans la page, sans recompression.", "Aucune."],
  sign: ["Signer", "Pose des signatures visuelles (dessin, texte, image vectorisée), paraphes, dates, mentions et cases, aplatis dans le contenu des pages. Signature par lots, sur toutes les pages avec exclusions, mise à jour incrémentale pour les PDF déjà signés. La signature par certificat (PAdES B-B) se fait depuis l'écran Signer.", "Une signature visuelle n'atteste pas l'identité du signataire. Le texte utilise Helvetica (caractères latins)."],
  edit: ["Modifier", "Ajoute des calques : texte multiligne, images, rectangles, ellipses, lignes, flèches, dessin à main levée, surlignage. Ordre, opacité, rotation, annuler / rétablir. Les calques sont intégrés au contenu des pages.", "Le texte d'origine du PDF n'est pas modifiable ; polices standard (caractères latins occidentaux)."],
  merge: ["Fusionner", "Réunit plusieurs PDF en un, dans l'ordre choisi, avec rotation par fichier et conservation des signets (option).", "Les champs de formulaire de même nom dans plusieurs fichiers peuvent entrer en conflit."],
  split: ["Diviser", "Découpe par plages, par paquets de N pages, par pages choisies, une page par fichier, ou par taille maximale ; option pour réunir les plages extraites.", "La taille maximale est approchée (ressources partagées entre pages)."],
  organize: ["Organiser", "Réordonne, supprime, fait pivoter, duplique des pages, insère des pages blanches ou celles d'un autre PDF (écran dédié).", "Aucune."],
  page_numbers: ["Numéros de pages", "Ajoute des numéros : 9 positions, marges, première page et numéro de départ, plage, format (`{n}`, `Page {n} sur {total}`, texte libre), police, taille, couleur, pages en vis-à-vis.", "Polices standard (caractères latins)."],
  crop: ["Rogner", "Rogne par marges numériques ou par zone tracée, sur une page ou toutes, avec détection automatique des marges.", "Le rognage masque (CropBox) : le contenu hors zone reste dans le fichier. Pour supprimer du contenu, utilisez Censurer."],
  compress: ["Compresser", "Trois niveaux : rééchantillonnage et recodage JPEG des images, suppression des objets inutilisés, compression des flux. Affiche la taille avant / après.", "Nécessite qpdf (embarqué). Un PDF déjà optimisé gagne peu."],
  repair: ["Réparer", "Reconstruit la table des objets et récupère ce qui peut l'être (qpdf), avec un rapport.", "Un fichier très endommagé peut perdre des pages."],
  protect: ["Protéger", "Mot de passe d'ouverture et/ou propriétaire, chiffrement AES-256, permissions (impression, copie, modification).", "Les permissions dépendent du respect des lecteurs PDF."],
  unlock: ["Déverrouiller", "Retire la protection d'un PDF dont vous fournissez le mot de passe.", "Pas de force brute ni de contournement : sans le mot de passe, rien n'est possible."],
  watermark: ["Filigrane", "Texte ou image, 9 positions ou mosaïque, opacité, rotation, police, taille, couleur, plage de pages, au-dessus ou au-dessous du contenu.", "Un filigrane peut être retiré par un outil d'édition : ce n'est pas une protection."],
  images_to_pdf: ["Images → PDF", "JPG, PNG, WebP, TIFF (HEIC sous macOS) vers PDF : format A4, Letter ou ajusté, orientation, marges, un PDF par image ou un seul. Les JPEG sont intégrés sans recodage.", "HEIC seulement sous macOS."],
  forms: ["Formulaires", "Remplit les champs existants, en crée (texte, date, case, radio, listes, signature), détecte des champs sur les traits et les cases, pose une signature de la bibliothèque dans un champ de signature, aplatit.", "Les formulaires XFA ne sont pas pris en charge."],
  word_to_pdf: ["Word → PDF", "Convertit doc, docx, odt, rtf avec LibreOffice (embarqué, profil temporaire).", "Rendu de LibreOffice : de légères différences avec Word sont possibles (polices)."],
  powerpoint_to_pdf: ["PowerPoint → PDF", "Convertit ppt, pptx, odp avec LibreOffice.", "Animations et transitions ignorées."],
  excel_to_pdf: ["Excel → PDF", "Convertit xls, xlsx, ods, csv avec LibreOffice.", "La mise en page suit les zones d'impression du classeur."],
  pdf_to_pdfa: ["PDF → PDF/A", "Archivage longue durée, niveaux 1b, 2b, 3b : polices incorporées (Liberation), profil sRGB, métadonnées XMP, retrait des éléments interdits. Le fichier n'est produit que si le contrôle de conformité passe ; la CI valide avec veraPDF.", "Couleurs CMJN et polices à symboles non incorporées non gérées ; transparence, calques et JPEG 2000 interdits en 1b."],
  scan: ["Numériser", "Photos ou images de documents → PDF : recadrage sur la feuille, redressement (±10°), couleur / gris / noir et blanc. Réception depuis le téléphone par QR code (serveur local temporaire).", "Scanners connectés non pris en charge ; perspective non corrigée."],
  workflow: ["Flux de travail", "Enchaîne des outils ; les fichiers produits par une étape passent à la suivante. Flux nommés, import / export JSON, dossiers surveillés. CLI : `laboitepdf run flux.json *.pdf`.", "Une étape Signer exige la bibliothèque déverrouillée ; pas de dossier surveillé pour un flux qui signe."],
  ocr: ["OCR", "Rend un PDF numérisé indexable : calque de texte invisible aligné, langues au choix, export texte brut. Les pages qui ont déjà du texte sont ignorées (option).", "Qualité dépendant de la numérisation (300 ppp conseillés)."],
  redact: ["Censurer", "Zones tracées ou recherche (texte, expression régulière, e-mails, téléphones, IBAN). Le texte et les pixels sont supprimés de la copie, pas masqués ; métadonnées, pièces jointes et scripts retirés en option.", "Les pages censurées deviennent des images (200 ppp), leur texte restant reste cherchable. Les signets ne sont pas modifiés."],
  compare: ["Comparer", "Deux PDF côte à côte (défilement synchronisé) ou superposés au pixel ; différences de texte (ajouts, suppressions, modifications) listées et surlignées ; rapport PDF.", "Documents très différents : liste approchée. La superposition compare les pages à numéro égal."],
  pdf_to_images: ["PDF → images", "Une image PNG ou JPEG par page (36 à 600 ppp), ou extraction des images incorporées (une seule fois chacune).", "Les images extraites sont converties en PNG ou JPEG."],
  pdf_to_markdown: ["PDF → Markdown", "Titres, paragraphes, listes, tableaux (avec ou sans bordures), liens et images (dossier `images/` dans un ZIP). OCR préalable des pages numérisées si Tesseract est présent.", "Structure reconstruite, pas la mise en page ; plus de deux colonnes mal interprétées."],
  pdf_to_word: ["PDF → Word", "Document Word modifiable : styles de titres, paragraphes, listes, tableaux, liens, images.", "Polices, couleurs et dessins ne sont pas repris."],
  pdf_to_powerpoint: ["PDF → PowerPoint", "Une diapositive par page, texte modifiable à son emplacement, images placées ; page sans texte en image de fond.", "Dessins vectoriels non repris ; tableaux en texte tabulé."],
  pdf_to_excel: ["PDF → Excel", "Une feuille par tableau détecté (avec ou sans bordures), nombres et pourcentages reconnus (formats français et anglais).", "Sans tableau détecté : le texte ligne à ligne, une feuille par page."],
  summarize: ["Résumer", "Résumé court, détaillé ou points clés, par un modèle installé sur cet ordinateur (Ollama). Désactivé par défaut (Préférences).", "Le modèle peut se tromper : relisez. Les longs documents sont résumés par morceaux."],
  rewrite: ["Remplacer du texte", "Remplace le texte de blocs choisis par un nouveau texte, à sa place (taille ajustée). Utilisé par l'Assistant IA pour appliquer une proposition validée ; entièrement local.", "Comme la traduction : mise en page approchée, texte imbriqué recouvert d'un fond blanc."],
  translate: ["Traduire", "Traduit chaque bloc de texte et le réécrit à sa place (taille ajustée), avec un modèle local (Ollama). Désactivé par défaut.", "Tableaux et texte des images non traduits ; mise en page approchée ; traduction automatique à relire."],
};

const dir = join(root, "docs", "outils");
mkdirSync(dir, { recursive: true });
const index = ["# Outils\n", "Une page par outil. Les options par défaut sont celles du code (`laboitepdf tools`).\n"];
for (const { tool, default_options } of tools) {
  const [title, desc, limits] = TEXT[tool.id] ?? [tool.id, "", ""];
  const accepts = tool.accepts.map((e) => `.${e}`).join(", ");
  const mode = tool.input_mode === "all" ? "tous les fichiers ensemble" : "chaque fichier séparément";
  const md = `# ${title}

${desc}

- Identifiant : \`${tool.id}\` · Entrées : ${accepts} (${mode})
- Suffixe de sortie par défaut : ${tool.default_suffix ? `\`${tool.default_suffix}\`` : "aucun"} ; l'original n'est jamais modifié.

## Limites

${limits}

## Ligne de commande

\`\`\`sh
laboitepdf ${tool.id} --options '${JSON.stringify(default_options)}' -o sortie/ fichier.${tool.accepts[0]}
\`\`\`

## Options par défaut

\`\`\`json
${JSON.stringify(default_options, null, 2)}
\`\`\`
`;
  writeFileSync(join(dir, `${tool.id}.md`), md);
  index.push(`- [${title}](${tool.id}.md) — ${desc.split(". ")[0]}.`);
}
// Outil propre à l'app (fenêtre web) : pas de CLI.
writeFileSync(join(dir, "html_to_pdf.md"), `# HTML → PDF

Convertit une page web (URL, réseau utilisé seulement au clic sur Convertir) ou un fichier HTML local : format A4 ou Letter, orientation, marges, largeur d'écran simulée, masquage des bannières (option). Rendu par la WebView du système.

- Disponible dans l'application seulement (pas en ligne de commande).

## Limites

Le rendu dépend de la WebView du système (WebKit sous macOS et Linux, WebView2 sous Windows). Les pages qui exigent une connexion ou du JavaScript lourd peuvent être incomplètes.
`);
index.push("- [HTML → PDF](html_to_pdf.md) — Convertit une page web ou un fichier HTML local.");
writeFileSync(join(dir, "assistant.md"), `# Assistant IA

Améliorer, corriger, reformuler, rédiger, résumer ou traduire le texte de blocs choisis dans un PDF (ou un texte libre), avec le modèle local (Ollama) ou un service en ligne : Anthropic (Claude), Google (Gemini), OpenAI (ChatGPT), Alibaba (Qwen), Mistral, DeepSeek, ou tout service compatible OpenAI.

- Disponible dans l'application seulement.
- Services en ligne désactivés par défaut, activés un par un (Préférences → Services d'IA en ligne) avec votre clé d'API, gardée dans le trousseau du système.
- Avant chaque envoi en ligne : domaine, modèle et texte exact affichés, envoi sur confirmation.
- Le résultat est une proposition : copier, enregistrer en .txt, ou appliquer à une copie du PDF (un paragraphe par bloc).

## Limites

Le texte envoyé à un service en ligne quitte l'ordinateur et suit les conditions de ce service. Une IA peut se tromper : relisez. L'application au PDF suit les limites de « Remplacer du texte ».
`);
index.push("- [Assistant IA](assistant.md) — Améliorer, corriger, rédiger, traduire avec un modèle local ou un service en ligne.");
writeFileSync(join(dir, "README.md"), `${index.join("\n")}\n`);
console.log(`${tools.length} pages écrites dans docs/outils/`);
