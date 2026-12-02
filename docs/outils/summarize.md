# Résumer

Résumé court, détaillé ou points clés, par un modèle installé sur cet ordinateur (Ollama). Désactivé par défaut (Préférences).

- Identifiant : `summarize` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_resume` ; l'original n'est jamais modifié.

## Limites

Le modèle peut se tromper : relisez. Les longs documents sont résumés par morceaux.

## Ligne de commande

```sh
laboitepdf summarize --options '{"language":"","length":"short","model":"","port":11434}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "language": "",
  "length": "short",
  "model": "",
  "port": 11434
}
```
