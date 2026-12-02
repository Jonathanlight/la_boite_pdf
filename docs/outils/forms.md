# Formulaires

Remplit les champs existants, en crée (texte, date, case, radio, listes, signature), détecte des champs sur les traits et les cases, pose une signature de la bibliothèque dans un champ de signature, aplatit.

- Identifiant : `forms` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_rempli` ; l'original n'est jamais modifié.

## Limites

Les formulaires XFA ne sont pas pris en charge.

## Ligne de commande

```sh
laboitepdf forms --options '{"create":[],"flatten":false,"stamps":[],"values":{}}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "create": [],
  "flatten": false,
  "stamps": [],
  "values": {}
}
```
