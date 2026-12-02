# PDF → PowerPoint

Une diapositive par page, texte modifiable à son emplacement, images placées ; page sans texte en image de fond.

- Identifiant : `pdf_to_powerpoint` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Dessins vectoriels non repris ; tableaux en texte tabulé.

## Ligne de commande

```sh
laboitepdf pdf_to_powerpoint --options '{"languages":["fra","eng"],"ocr":true}' -o sortie/ fichier.pdf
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
