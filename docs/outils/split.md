# Diviser

Découpe par plages, par paquets de N pages, par pages choisies, une page par fichier, ou par taille maximale ; option pour réunir les plages extraites.

- Identifiant : `split` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

La taille maximale est approchée (ressources partagées entre pages).

## Ligne de commande

```sh
laboitepdf split --options '{"mode":"every","n":1}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "mode": "every",
  "n": 1
}
```
