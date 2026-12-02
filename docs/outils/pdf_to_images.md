# PDF → images

Une image PNG ou JPEG par page (36 à 600 ppp), ou extraction des images incorporées (une seule fois chacune).

- Identifiant : `pdf_to_images` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Les images extraites sont converties en PNG ou JPEG.

## Ligne de commande

```sh
laboitepdf pdf_to_images --options '{"dpi":150,"format":"png","mode":"render","pages":{"kind":"all"},"quality":90}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "dpi": 150,
  "format": "png",
  "mode": "render",
  "pages": {
    "kind": "all"
  },
  "quality": 90
}
```
