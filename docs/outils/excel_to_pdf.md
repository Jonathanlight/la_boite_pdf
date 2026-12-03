# Excel → PDF

Convertit xls, xlsx, ods, csv avec LibreOffice.

- Identifiant : `excel_to_pdf` · Entrées : .xls, .xlsx, .ods, .csv, .fods (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

La mise en page suit les zones d'impression du classeur.

## Ligne de commande

```sh
laboitepdf excel_to_pdf --options '{}' -o sortie/ fichier.xls
```

## Options par défaut

```json
{}
```
