# Numéros de pages

Ajoute des numéros : 9 positions, marges, première page et numéro de départ, plage, format (`{n}`, `Page {n} sur {total}`, texte libre), police, taille, couleur, pages en vis-à-vis.

- Identifiant : `page_numbers` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_numerote` ; l'original n'est jamais modifié.

## Limites

Polices standard (caractères latins).

## Ligne de commande

```sh
laboitepdf page_numbers --options '{"color":"#000000","facing":false,"first_page":1,"font":"helvetica","format":"{n}","margin_x":36,"margin_y":28,"pages":{"kind":"all"},"position":"bottom_center","size":10,"start_number":1}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "color": "#000000",
  "facing": false,
  "first_page": 1,
  "font": "helvetica",
  "format": "{n}",
  "margin_x": 36,
  "margin_y": 28,
  "pages": {
    "kind": "all"
  },
  "position": "bottom_center",
  "size": 10,
  "start_number": 1
}
```
