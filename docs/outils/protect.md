# Protéger

Mot de passe d'ouverture et/ou propriétaire, chiffrement AES-256, permissions (impression, copie, modification).

- Identifiant : `protect` · Entrées : .pdf (chaque fichier séparément)
- Suffixe de sortie par défaut : `_protege` ; l'original n'est jamais modifié.

## Limites

Les permissions dépendent du respect des lecteurs PDF.

## Ligne de commande

```sh
laboitepdf protect --options '{"permissions":{"annotate":true,"assemble":true,"copy":true,"forms":true,"modify":true,"print":true,"print_high":true}}' -o sortie/ fichier.pdf
```

## Options par défaut

```json
{
  "permissions": {
    "annotate": true,
    "assemble": true,
    "copy": true,
    "forms": true,
    "modify": true,
    "print": true,
    "print_high": true
  }
}
```
