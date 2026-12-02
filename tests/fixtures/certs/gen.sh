#!/usr/bin/env bash
# Certificats de TEST uniquement (clés publiées dans le dépôt, sans aucune
# valeur). Mot de passe de tous les fichiers : « test-p12 ».
set -euo pipefail
O="${OPENSSL:-openssl}"
cd "$(dirname "$0")"
subj() { echo "/CN=$1/O=La Boite PDF - certificat de TEST/C=FR"; }
"$O" req -x509 -newkey rsa:2048 -nodes -keyout rsa.key -out rsa.crt -days 3650 -subj "$(subj 'Test RSA')" \
  -addext "keyUsage=digitalSignature,nonRepudiation" 2>/dev/null
"$O" req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes -keyout ec.key -out ec.crt -days 3650 \
  -subj "$(subj 'Test ECDSA')" -addext "keyUsage=digitalSignature,nonRepudiation" 2>/dev/null
# Moderne : PBES2 / AES-256, MAC SHA-256.
"$O" pkcs12 -export -inkey rsa.key -in rsa.crt -out rsa-aes.p12 -passout pass:test-p12
"$O" pkcs12 -export -inkey ec.key -in ec.crt -out ec-aes.p12 -passout pass:test-p12
# Historique : 3DES pour la clé, RC2-40 pour les certificats, MAC SHA-1.
"$O" pkcs12 -export -legacy -inkey rsa.key -in rsa.crt -out rsa-legacy.p12 -passout pass:test-p12
rm -f rsa.key ec.key
