# PDF → Word

Document Word modifiable : styles de titres, paragraphes, listes, tableaux, liens, images.

- Identifiant : `pdf_to_word` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Polices, couleurs et dessins ne sont pas repris.

## Ligne de commande

```sh
laboitepdf pdf_to_word --options '{"languages":["fra","eng"],"ocr":true}' -o sortie/ fichier.pdf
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
