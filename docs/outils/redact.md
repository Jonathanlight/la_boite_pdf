# Censurer

Zones tracées ou recherche (texte, expression régulière, e-mails, téléphones, IBAN). Le texte et les pixels sont supprimés de la copie, pas masqués ; métadonnées, pièces jointes et scripts retirés en option.

- Identifiant : `redact` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_censure` ; l'original n'est jamais modifié.

## Limites

Les pages censurées deviennent des images (200 ppp), leur texte restant reste cherchable. Les signets ne sont pas modifiés.

## Ligne de commande

```sh
laboitepdf redact --options '{"clean_metadata":true,"dpi":200,"patterns":[],"zones":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "clean_metadata": true,
  "dpi": 200,
  "patterns": [],
  "zones": []
}
```
