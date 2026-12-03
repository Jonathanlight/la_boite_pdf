# Faire pivoter

Fait pivoter des pages de 90°, 180° ou 270° : tout le document, pages paires ou impaires, portrait ou paysage, ou une sélection (`1-3, 5, 8-`). La rotation est enregistrée dans la page, sans recompression.

- Identifiant : `rotate` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_pivote` ; l'original n'est jamais modifié.

## Limites

Aucune.

## Ligne de commande

```sh
laboitepdf rotate --options '{"angle":"90","pages":{"kind":"all"}}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "angle": "90",
  "pages": {
    "kind": "all"
  }
}
```
