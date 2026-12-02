# Déverrouiller

Retire la protection d'un PDF dont vous fournissez le mot de passe.

- Identifiant : `unlock` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_deverrouille` ; l'original n'est jamais modifié.

## Limites

Pas de force brute ni de contournement : sans le mot de passe, rien n'est possible.

## Ligne de commande

```sh
laboitepdf unlock --options '{}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{}
```
