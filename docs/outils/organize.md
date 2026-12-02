# Organiser

Réordonne, supprime, fait pivoter, duplique des pages, insère des pages blanches ou celles d'un autre PDF (écran dédié).

- Identifiant : `organize` · Entrées : .pdf (tous les fichiers ensemble)
- Suffixe de sortie par défaut : `_organise` ; l'original n'est jamais modifié.

## Limites

Aucune.

## Ligne de commande

```sh
laboitepdf organize --options '{"pages":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "pages": []
}
```
