# Réparer

Reconstruit la table des objets et récupère ce qui peut l'être (qpdf), avec un rapport.

- Identifiant : `repair` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_repare` ; l'original n'est jamais modifié.

## Limites

Un fichier très endommagé peut perdre des pages.

## Ligne de commande

```sh
laboitepdf repair --options '{}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{}
```
