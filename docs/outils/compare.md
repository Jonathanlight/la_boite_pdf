# Comparer

Deux PDF côte à côte (défilement synchronisé) ou superposés au pixel ; différences de texte (ajouts, suppressions, modifications) listées et surlignées ; rapport PDF.

- Identifiant : `compare` · Entrées : .pdf (tous les fichiers ensemble)
- Suffixe de sortie par défaut : `_comparaison` ; l'original n'est jamais modifié.

## Limites

Documents très différents : liste approchée. La superposition compare les pages à numéro égal.

## Ligne de commande

```sh
laboitepdf compare --options '{}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{}
```
