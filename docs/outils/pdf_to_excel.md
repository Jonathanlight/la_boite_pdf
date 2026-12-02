# PDF → Excel

Une feuille par tableau détecté (avec ou sans bordures), nombres et pourcentages reconnus (formats français et anglais).

- Identifiant : `pdf_to_excel` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Sans tableau détecté : le texte ligne à ligne, une feuille par page.

## Ligne de commande

```sh
laboitepdf pdf_to_excel --options '{"languages":["fra","eng"],"ocr":true}' -o sortie/ fichier.pdf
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
