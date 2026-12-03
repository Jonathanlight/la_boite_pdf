# Flux de travail

Enchaîne des outils ; les fichiers produits par une étape passent à la suivante. Flux nommés, import / export JSON, dossiers surveillés. CLI : `laboitepdf run flux.json *.pdf`.

- Identifiant : `workflow` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_traite` ; l'original n'est jamais modifié.

## Limites

Une étape Signer exige la bibliothèque déverrouillée ; pas de dossier surveillé pour un flux qui signe.

## Ligne de commande

```sh
laboitepdf workflow --options '{"name":"","steps":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "name": "",
  "steps": []
}
```
