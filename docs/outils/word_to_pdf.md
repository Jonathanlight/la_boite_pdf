# Word → PDF

Convertit doc, docx, odt, rtf avec LibreOffice (embarqué, profil temporaire).

- Identifiant : `word_to_pdf` · Entrées : .doc, .docx, .odt, .rtf, .fodt (chaque fichier séparément)
- Suffixe de sortie par défaut : aucun ; l'original n'est jamais modifié.

## Limites

Rendu de LibreOffice : de légères différences avec Word sont possibles (polices).

## Ligne de commande

```sh
laboitepdf word_to_pdf --options '{}' -o sortie/ fichier.doc
```

## Options par défaut

```json
{}
```
