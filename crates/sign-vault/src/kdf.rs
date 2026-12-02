//! Dérivation d'une clé de chiffrement à partir d'un mot de passe
//! (Argon2id), pour le verrouillage du coffre et l'export.

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::MasterKey;
use crate::error::{Result, VaultError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Mémoire en Kio.
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl Default for KdfParams {
    /// Recommandation OWASP haute : 64 Mio, 3 passes.
    fn default() -> Self {
        KdfParams {
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 1,
        }
    }
}

impl KdfParams {
    /// Paramètres légers, réservés aux tests.
    pub fn fast_for_tests() -> Self {
        KdfParams {
            memory_kib: 1024,
            iterations: 1,
            parallelism: 1,
        }
    }

    /// Refuse des paramètres absurdes lus dans un fichier (trop faibles ou
    /// assez lourds pour bloquer la machine).
    fn checked(self) -> Result<Params> {
        let sane = (1024..=1024 * 1024).contains(&self.memory_kib)
            && (1..=20).contains(&self.iterations)
            && (1..=8).contains(&self.parallelism);
        if !sane {
            return Err(VaultError::Corrupted);
        }
        Params::new(self.memory_kib, self.iterations, self.parallelism, Some(32))
            .map_err(|_| VaultError::Corrupted)
    }
}

pub fn derive(password: &str, salt: &[u8], params: KdfParams) -> Result<MasterKey> {
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.checked()?);
    let mut out = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(password.as_bytes(), salt, out.as_mut())
        .map_err(|_| VaultError::Crypto)?;
    MasterKey::from_bytes(out.as_ref())
}

pub fn random_salt() -> [u8; 16] {
    use aes_gcm::aead::rand_core::RngCore;
    let mut salt = [0u8; 16];
    aes_gcm::aead::OsRng.fill_bytes(&mut salt);
    salt
}
