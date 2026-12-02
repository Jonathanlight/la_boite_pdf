# Fixtures de test

Les fixtures synthétiques se régénèrent avec :

```sh
cargo run -p pdf-core --example gen_fixtures
```

| Fichier | Contenu | Utilisé par |
|---|---|---|
| `simple.pdf` | 3 pages A4, texte « Page n » et un cadre | tous |
| `orientations.pdf` | portrait, paysage, portrait | sélection portrait/paysage |
| `inherited-rotate.pdf` | `/Rotate 90` hérité du nœud `/Pages` | rotation |
| `pages-500.pdf` | 500 pages | lots, performance |
| `encrypted-aes256.pdf` | AES-256, utilisateur `secret`, propriétaire `owner` | mots de passe |
| `corrupted.pdf` | `simple.pdf` tronqué, avec des octets parasites | robustesse |
| `not-a-pdf.pdf` | fichier texte portant l'extension `.pdf` | robustesse |
| `layout-report.pdf` | page HTML (titres, gras, liste à puces dessinées, tableau à filets) imprimée par WebKit ; source dans `sources/` | mise en page, conversions depuis PDF |
| `layout-columns.pdf` | deux colonnes CSS et tableau sans bordures, imprimé par WebKit ; source dans `sources/` | ordre de lecture, tableaux sans filets |

Certificats de test (`certs/`, régénérables avec `certs/gen.sh` et OpenSSL
3) : `rsa-aes.p12` et `ec-aes.p12` (PBES2/AES), `rsa-legacy.p12`
(3DES + RC2-40). Mot de passe : `test-p12`. Les clés sont publiques et
n'ont aucune valeur.

Fixtures à ajouter au jalon qui en a besoin. Ce sont de vrais fichiers, pas
des imitations synthétiques :

| Fichier | Jalon | Exigence |
|---|---|---|
| `scanned.pdf` | J5 (OCR) | vraie numérisation, avec un léger angle |
| `form.pdf` | J6 | AcroForm : texte, cases, radio, liste, champ de signature vide |
| `signed.pdf` | J7 | signature PAdES produite par un autre logiciel (Acrobat), pour la vérification croisée |
| `rtl.pdf` | J7 | arabe ou hébreu, polices incorporées |
| `cjk.pdf` | J7 | chinois ou japonais, police CID |
