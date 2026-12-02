# Traduire

Traduit chaque bloc de texte et le réécrit à sa place (taille ajustée), avec un modèle local (Ollama). Désactivé par défaut.

- Identifiant : `translate` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_traduit` ; l'original n'est jamais modifié.

## Limites

Tableaux et texte des images non traduits ; mise en page approchée ; traduction automatique à relire.

## Ligne de commande

```sh
laboitepdf translate --options '{"model":"","port":11434,"target":"English"}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "model": "",
  "port": 11434,
  "target": "English"
}
```
