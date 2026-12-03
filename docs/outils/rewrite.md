# Remplacer du texte

Remplace le texte de blocs choisis par un nouveau texte, à sa place (taille ajustée). Utilisé par l'Assistant IA pour appliquer une proposition validée ; entièrement local.

- Identifiant : `rewrite` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_revu` ; l'original n'est jamais modifié.

## Limites

Comme la traduction : mise en page approchée, texte imbriqué recouvert d'un fond blanc.

## Ligne de commande

```sh
laboitepdf rewrite --options '{"edits":[]}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "edits": []
}
```
