# PDF → Markdown

Titres, paragraphes, listes, tableaux (avec ou sans bordures), liens et images (dossier `images/` dans un ZIP). OCR préalable des pages numérisées si Tesseract est présent.

- Identifiant : `pdf_to_markdown` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Structure reconstruite, pas la mise en page ; plus de deux colonnes mal interprétées.

## Ligne de commande

```sh
laboitepdf pdf_to_markdown --options '{"languages":["fra","eng"],"ocr":true}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "languages": [
    "fra",
    "eng"
  ],
  "ocr": true
}
```
