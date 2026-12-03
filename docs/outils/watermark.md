# Filigrane

Texte ou image, 9 positions ou mosaïque, opacité, rotation, police, taille, couleur, plage de pages, au-dessus ou au-dessous du contenu.

- Identifiant : `watermark` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_filigrane` ; l'original n'est jamais modifié.

## Limites

Un filigrane peut être retiré par un outil d'édition : ce n'est pas une protection.

## Ligne de commande

```sh
laboitepdf watermark --options '{"below":false,"mark":{"color":"#C0392B","font":"helvetica_bold","size":60,"text":"CONFIDENTIEL","type":"text"},"opacity":0.3,"pages":{"kind":"all"},"placement":"single","position":"middle_center","rotation":45}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "below": false,
  "mark": {
    "color": "#C0392B",
    "font": "helvetica_bold",
    "size": 60,
    "text": "CONFIDENTIEL",
    "type": "text"
  },
  "opacity": 0.3,
  "pages": {
    "kind": "all"
  },
  "placement": "single",
  "position": "middle_center",
  "rotation": 45
}
```
