# Modifier

Ajoute des calques : texte multiligne, images, rectangles, ellipses, lignes, flèches, dessin à main levée, surlignage. Ordre, opacité, rotation, annuler / rétablir. Les calques sont intégrés au contenu des pages.

- Identifiant : `edit` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_modifie` ; l'original n'est jamais modifié.

## Limites

Le texte d'origine du PDF n'est pas modifiable ; polices standard (caractères latins occidentaux).

## Ligne de commande

```sh
laboitepdf edit --options '{"incremental":false,"placements":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "incremental": false,
  "placements": []
}
```
