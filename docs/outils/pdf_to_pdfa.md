# PDF → PDF/A

Archivage longue durée, niveaux 1b, 2b, 3b : polices incorporées (Liberation), profil sRGB, métadonnées XMP, retrait des éléments interdits. Le fichier n'est produit que si le contrôle de conformité passe ; la CI valide avec veraPDF.

- Identifiant : `pdf_to_pdfa` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_pdfa` ; l'original n'est jamais modifié.

## Limites

Couleurs CMJN et polices à symboles non incorporées non gérées ; transparence, calques et JPEG 2000 interdits en 1b.

## Ligne de commande

```sh
laboitepdf pdf_to_pdfa --options '{"level":"2b"}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "level": "2b"
}
```
