# Numériser

Photos ou images de documents → PDF : recadrage sur la feuille, redressement (±10°), couleur / gris / noir et blanc. Réception depuis le téléphone par QR code (serveur local temporaire).

- Identifiant : `scan` · Entrées : .jpg, .jpeg, .png, .webp, .tif, .tiff, .heic, .heif (tous les fichiers ensemble)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Scanners connectés non pris en charge ; perspective non corrigée.

## Ligne de commande

```sh
laboitepdf scan --options '{"enhance":{"crop":true,"deskew":true,"mode":"gray"},"page_size":"a4"}' -o sortie/ fichier.jpg
```

## Options par défaut

```json
{
  "enhance": {
    "crop": true,
    "deskew": true,
    "mode": "gray"
  },
  "page_size": "a4"
}
```
