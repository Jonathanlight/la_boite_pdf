//! Chiffrement authentifié AES-256-GCM des fichiers du coffre.
//!
//! Format d'un fichier : `LBPV` | version (1 octet) | nonce (12 octets) |
//! texte chiffré + étiquette (16 octets). Les données associées (AAD)
//! lient le contenu à son identifiant : on ne peut pas échanger deux
//! fichiers du coffre sans que le déchiffrement échoue.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use zeroize::Zeroizing;

use crate::error::{Result, VaultError};

const MAGIC: &[u8; 4] = b"LBPV";
const VERSION: u8 = 1;
const NONCE_LEN: usize = 12;
const HEADER_LEN: usize = MAGIC.len() + 1 + NONCE_LEN;

/// Clé maîtresse de 256 bits, effacée de la mémoire à la libération.
pub struct MasterKey(Zeroizing<[u8; 32]>);

impl MasterKey {
    pub fn generate() -> Self {
        let key = Aes256Gcm::generate_key(&mut OsRng);
        let mut bytes = Zeroizing::new([0u8; 32]);
        bytes.copy_from_slice(&key);
        MasterKey(bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; 32] = bytes.try_into().map_err(|_| VaultError::InvalidKey)?;
        Ok(MasterKey(Zeroizing::new(arr)))
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    fn cipher(&self) -> Aes256Gcm {
        Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(self.0.as_ref()))
    }
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(***)")
    }
}

pub fn seal(key: &MasterKey, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let ciphertext = key
        .cipher()
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| VaultError::Crypto)?;
    let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Déchiffre et vérifie. Le résultat est effacé de la mémoire à la
/// libération.
pub fn open(key: &MasterKey, data: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if data.len() < HEADER_LEN || &data[..4] != MAGIC {
        return Err(VaultError::Corrupted);
    }
    if data[4] != VERSION {
        return Err(VaultError::UnsupportedVersion(data[4]));
    }
    let nonce = Nonce::from_slice(&data[5..HEADER_LEN]);
    key.cipher()
        .decrypt(
            nonce,
            Payload {
                msg: &data[HEADER_LEN..],
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| VaultError::Crypto)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper_detection() {
        let key = MasterKey::generate();
        let sealed = seal(&key, b"<svg/>", b"id-1").unwrap();
        assert_eq!(open(&key, &sealed, b"id-1").unwrap().as_slice(), b"<svg/>");

        assert!(open(&key, &sealed, b"id-2").is_err(), "AAD différente");
        assert!(
            open(&MasterKey::generate(), &sealed, b"id-1").is_err(),
            "autre clé"
        );

        let mut tampered = sealed.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(open(&key, &tampered, b"id-1").is_err(), "contenu modifié");
        assert!(open(&key, b"LBPV", b"id-1").is_err(), "fichier tronqué");
    }

    #[test]
    fn nonces_are_unique() {
        let key = MasterKey::generate();
        let a = seal(&key, b"x", b"").unwrap();
        let b = seal(&key, b"x", b"").unwrap();
        assert_ne!(a, b);
    }
}
