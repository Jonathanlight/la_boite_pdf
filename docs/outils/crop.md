# Rogner

Rogne par marges numériques ou par zone tracée, sur une page ou toutes, avec détection automatique des marges.

- Identifiant : `crop` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_rogne` ; l'original n'est jamais modifié.

## Limites

Le rognage masque (CropBox) : le contenu hors zone reste dans le fichier. Pour supprimer du contenu, utilisez Censurer.

## Ligne de commande

```sh
laboitepdf crop --options '{"area":{"bottom":0,"left":0,"mode":"margins","right":0,"top":0},"pages":{"kind":"all"}}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "area": {
    "bottom": 0,
    "left": 0,
    "mode": "margins",
    "right": 0,
    "top": 0
  },
  "pages": {
    "kind": "all"
  }
}
```
