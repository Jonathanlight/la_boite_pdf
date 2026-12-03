# OCR

Rend un PDF numérisé indexable : calque de texte invisible aligné, langues au choix, export texte brut. Les pages qui ont déjà du texte sont ignorées (option).

- Identifiant : `ocr` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_ocr` ; l'original n'est jamais modifié.

## Limites

Qualité dépendant de la numérisation (300 ppp conseillés).

## Ligne de commande

```sh
laboitepdf ocr --options '{"dpi":300,"export_text":false,"languages":["fra","eng"],"skip_text_pages":true}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "dpi": 300,
  "export_text": false,
  "languages": [
    "fra",
    "eng"
  ],
  "skip_text_pages": true
}
```
