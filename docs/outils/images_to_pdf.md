# Images → PDF

JPG, PNG, WebP, TIFF (HEIC sous macOS) vers PDF : format A4, Letter ou ajusté, orientation, marges, un PDF par image ou un seul. Les JPEG sont intégrés sans recodage.

- Identifiant : `images_to_pdf` · Entrées : .jpg, .jpeg, .png, .webp, .tif, .tiff, .heic, .heif (tous les fichiers ensemble)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

HEIC seulement sous macOS.

## Ligne de commande

```sh
laboitepdf images_to_pdf --options '{"margin":20,"orientation":"auto","page_size":"a4","single":true}' -o sortie/ fichier.jpg
```

## Options par défaut

```json
{
  "margin": 20,
  "orientation": "auto",
  "page_size": "a4",
  "single": true
}
```
