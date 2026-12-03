# Fusionner

Réunit plusieurs PDF en un, dans l'ordre choisi, avec rotation par fichier et conservation des signets (option).

- Identifiant : `merge` · Entrées : .pdf (tous les fichiers ensemble)
- Suffixe de sortie par défaut : `_fusion` ; l'original n'est jamais modifié.

## Limites

Les champs de formulaire de même nom dans plusieurs fichiers peuvent entrer en conflit.

## Ligne de commande

```sh
laboitepdf merge --options '{"bookmarks":true,"rotations":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "bookmarks": true,
  "rotations": []
}
```
