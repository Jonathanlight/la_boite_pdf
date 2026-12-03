# Compresser

Trois niveaux : rééchantillonnage et recodage JPEG des images, suppression des objets inutilisés, compression des flux. Affiche la taille avant / après.

- Identifiant : `compress` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_compresse` ; l'original n'est jamais modifié.

## Limites

Nécessite qpdf (embarqué). Un PDF déjà optimisé gagne peu.

## Ligne de commande

```sh
laboitepdf compress --options '{"level":"recommended"}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "level": "recommended"
}
```
