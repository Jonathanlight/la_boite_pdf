# Signer

Pose des signatures visuelles (dessin, texte, image vectorisée), paraphes, dates, mentions et cases, aplatis dans le contenu des pages. Signature par lots, sur toutes les pages avec exclusions, mise à jour incrémentale pour les PDF déjà signés. La signature par certificat (PAdES B-B) se fait depuis l'écran Signer.

- Identifiant : `sign` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_signe` ; l'original n'est jamais modifié.

## Limites

Une signature visuelle n'atteste pas l'identité du signataire. Le texte utilise Helvetica (caractères latins).

## Ligne de commande

```sh
laboitepdf sign --options '{"incremental":false,"placements":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "incremental": false,
  "placements": []
}
```
