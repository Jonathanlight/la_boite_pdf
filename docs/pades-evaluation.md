# Signature par certificat (PAdES) : évaluation des crates Rust

Date : 2026-12-02. Objectif du J2 : importer un certificat PKCS#12, signer
en PAdES B-B (hors ligne), puis vérifier les signatures d'un PDF.

## Ce qu'il faut produire

1. **Lire un `.p12`/`.pfx`** : vérifier son MAC, déchiffrer la clé privée et
   les certificats. Deux familles de chiffrement existent en pratique :
   PBES2 (AES, fichiers récents) et PBE PKCS#12 historique (3DES, RC2-40),
   encore produit par Windows et les anciens OpenSSL.
2. **Construire une structure CMS SignedData détachée** (`adbe.pkcs7.detached`
   / `ETSI.CAdES.detached`) avec ses attributs signés : `content-type`,
   `message-digest` et `signing-certificate-v2` (ESS, obligatoire en PAdES
   B-B). Pas de `signing-time` dans les attributs signés : PAdES place la
   date dans `/M`.
3. **Écrire le PDF** : un champ de signature, un dictionnaire `/Sig` avec
   `/ByteRange` et un espace réservé `/Contents`, en mise à jour
   incrémentale, puis calculer l'empreinte sur les plages et y insérer le
   CMS.
4. **Vérifier** : retrouver chaque signature, recalculer l'empreinte des
   plages, la comparer à `message-digest`, vérifier la signature RSA ou
   ECDSA des attributs, contrôler que la signature couvre tout le fichier
   (sinon, le document a été modifié depuis), et lire le certificat.

## Crates examinées

| Crate | Version | Licence | Rôle | Verdict |
|---|---|---|---|---|
| `cms` (RustCrypto) | 0.2.3 stable · 0.3.0-rc | MIT/Apache | SignedData : analyse et **construction** (`SignedDataBuilder`, attributs signés libres) | **Retenue (0.2.3)** |
| `x509-cert` | 0.2.5 · 0.3.1 | MIT/Apache | certificats, et création du certificat auto-signé de test | Retenue (0.2.5, alignée sur `cms` 0.2) |
| `pkcs12` | 0.1.0 · 0.2.0-rc | MIT/Apache | structures PFX, dérivation de clé PKCS#12 | Retenue (0.1.0) |
| `pkcs5` | 0.7.1 | MIT/Apache | PBES2 (AES-CBC, PBKDF2) | Retenue |
| `rsa` / `p256` / `p384` / `ecdsa` | 0.9 / 0.13 / 0.13 / 0.16 | MIT/Apache | signer et vérifier | Retenues |
| `p12-keystore` | 0.4.1 | MIT/Apache | lecture et écriture de PKCS#12 complètes | Écartée pour l'instant : elle dépend de `cms` 0.3.0-rc et `pkcs12` 0.2.0-rc (préversions) |
| `cryptographic-message-syntax` | 0.28 | **MPL-2.0** | CMS complet | Écartée : licence copyleft au niveau du fichier, dernière version d'août 2025, pile `bcder` différente |
| `openssl` | 0.10 | Apache-2.0 (OpenSSL 3) | tout | Écartée : bibliothèque C à embarquer et compiler sur trois OS, surface d'attaque, binaire plus lourd |
| `pdf_signing`, `pdf-sign` | 0.3, 0.1 | MIT/Apache | signature PDF | Écartées : très peu utilisées (≈ 1 000 et 9 téléchargements), PAdES incomplet |
| `x509-verify` | 0.4 | MIT/Apache | vérification de signatures de certificats | Utile pour la chaîne au J2, mais sur la pile der 0.8 : à remplacer par quelques lignes sur la pile 0.7 |

### Deux piles RustCrypto incompatibles entre elles

- **Pile récente** (der 0.8, x509-cert 0.3, rsa 0.10, signature 3) : son
  module CMS (`cms` 0.3) n'existe qu'en préversion (rc.2).
- **Pile stable** (der 0.7, x509-cert 0.2, `cms` 0.2.3, rsa 0.9, signature 2)
  : complète et cohérente. Elle s'accorde aussi avec `aes-gcm` 0.10,
  qu'utilise déjà le coffre.

**Choix : la pile stable.** On passera à la pile récente quand `cms` 0.3
sortira en version stable : l'API est proche et le changement restera
localisé dans `crates/pdf-core/src/pades/`.

Note sur `rsa` 0.9 : l'avis RUSTSEC-2023-0071 (attaque par canal auxiliaire
« Marvin ») concerne le **déchiffrement** RSA. Nous ne faisons que signer
et vérifier, donc l'avis ne nous concerne pas, mais il sera signalé par
`cargo audit`. On l'ignorera explicitement, avec cette justification.

## Faut-il écrire la structure CMS à la main ?

**Non pour le CMS lui-même** : `cms::builder::SignedDataBuilder` produit un
SignedData conforme, avec certificats et attributs signés. Restent à écrire
nous-mêmes, en petites parties :

| Élément maison | Taille estimée | Pourquoi |
|---|---|---|
| Attribut ESS `signing-certificate-v2` | ≈ 40 lignes (structures `der` dérivées) | aucune crate stable ne le fournit ; il est obligatoire en PAdES B-B |
| Déchiffrement PKCS#12 (MAC, PBES2 et PBE 3DES/RC2) | ≈ 150 lignes | `pkcs12` 0.1 ne décrit que les structures |
| Côté PDF : champ, `/Sig`, `/ByteRange`, `/Contents` réservé, mise à jour incrémentale | ≈ 250 lignes | aucune crate fiable ; lopdf fournit la mise à jour incrémentale |
| Vérification (empreinte, attributs, signature, couverture du fichier) | ≈ 200 lignes | même raison |

## Validation par un outil tiers

Le cahier des charges demande qu'une signature produite soit validée par un
outil tiers. Candidats hors ligne :

- **pyHanko** (MIT), en CI : `pyhanko sign validate`. Il vérifie
  l'intégrité, la couverture du fichier et le niveau PAdES, avec notre
  certificat auto-signé déclaré comme racine de confiance pour le test.
- `qpdf --check` (structure) et PDFium (le document s'ouvre et s'affiche).

Les tests Rust vérifieront en plus qu'une modification d'un seul octet dans
une plage signée est détectée.

## Limites assumées au J2

- PAdES **B-B** seulement. B-T (horodatage) et la vérification de
  révocation (OCSP, CRL) demandent le réseau : ce sera une action
  explicite, désactivée par défaut, dans un second temps.
- Aucun magasin de confiance n'est embarqué : le panneau dira « certificat
  non reconnu » plutôt que « valide » tant que l'utilisateur n'a pas fait
  confiance au certificat. L'interface ne promet aucune valeur juridique.
