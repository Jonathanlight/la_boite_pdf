//! Verrouillage du coffre.
//!
//! - `None` : la clé maîtresse est dans le trousseau du système ; le coffre
//!   s'ouvre sans demande.
//! - `Password` : la clé n'est plus dans le trousseau. Elle n'existe sur
//!   disque que chiffrée par une clé dérivée du mot de passe (Argon2id). Sans
//!   le mot de passe, le coffre est cryptographiquement illisible.
//! - `Biometric` : comme `Password` (le mot de passe reste le recours),
//!   avec en plus une copie de la clé dans le trousseau, libérée après
//!   Touch ID ou Windows Hello. C'est un contrôle de présence fourni par le
//!   système : il protège d'un accès opportuniste, pas d'un logiciel
//!   malveillant qui s'exécuterait sous la session de l'utilisateur.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::crypto::{self, MasterKey};
use crate::error::{Result, VaultError};
use crate::kdf::{self, KdfParams};
use crate::keys::KeyProvider;

const LOCK_FILE: &str = "lock.json";
const WRAP_AAD: &[u8] = b"laboitepdf:wrapped-key:v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LockMode {
    #[default]
    None,
    Password,
    Biometric,
}

/// Contenu de `lock.json`. Aucun secret en clair : `wrapped_key` est la clé
/// maîtresse chiffrée par la clé dérivée du mot de passe.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockConfig {
    pub mode: LockMode,
    #[serde(default)]
    pub auto_lock_minutes: u32,
    #[serde(default)]
    salt: Vec<u8>,
    #[serde(default)]
    params: Option<KdfParams>,
    #[serde(default)]
    wrapped_key: Vec<u8>,
}

impl Default for LockConfig {
    fn default() -> Self {
        LockConfig {
            mode: LockMode::None,
            auto_lock_minutes: 0,
            salt: vec![],
            params: None,
            wrapped_key: vec![],
        }
    }
}

fn path(dir: &Path) -> PathBuf {
    dir.join(LOCK_FILE)
}

impl LockConfig {
    pub fn load(dir: &Path) -> Result<Self> {
        match fs::read(path(dir)) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| VaultError::Index(e.to_string()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LockConfig::default()),
            Err(e) => Err(VaultError::io(path(dir), e)),
        }
    }

    fn save(&self, dir: &Path) -> Result<()> {
        let bytes =
            serde_json::to_vec_pretty(self).map_err(|e| VaultError::Index(e.to_string()))?;
        crate::vault::write_atomic(&path(dir), &bytes)
    }

    /// Ouvre la clé avec le mot de passe.
    pub fn unwrap_with_password(&self, password: &str) -> Result<MasterKey> {
        let params = self.params.ok_or(VaultError::Corrupted)?;
        let kek = kdf::derive(password, &self.salt, params)?;
        let key = crypto::open(&kek, &self.wrapped_key, WRAP_AAD).map_err(|e| match e {
            VaultError::Crypto => VaultError::WrongPassword,
            other => other,
        })?;
        MasterKey::from_bytes(&key)
    }
}

/// Fournisseur de clé pour un coffre protégé par mot de passe.
pub struct PasswordKey<'a> {
    pub config: &'a LockConfig,
    pub password: &'a str,
}

impl KeyProvider for PasswordKey<'_> {
    fn load_or_create(&self) -> Result<MasterKey> {
        self.config.unwrap_with_password(self.password)
    }
}

/// Stockage de la clé dans le trousseau, abstrait pour les tests.
pub trait KeySlot {
    fn store(&self, key: &MasterKey) -> Result<()>;
    fn forget(&self) -> Result<()>;
}

/// Active ou change le verrouillage. `key` est la clé maîtresse du coffre,
/// déjà ouvert.
pub fn enable(
    dir: &Path,
    key: &MasterKey,
    mode: LockMode,
    password: &str,
    auto_lock_minutes: u32,
    params: KdfParams,
    slot: &dyn KeySlot,
) -> Result<()> {
    if mode == LockMode::None {
        return disable(dir, key, slot);
    }
    if password.chars().count() < 6 {
        return Err(VaultError::WeakPassword);
    }
    let salt = kdf::random_salt();
    let kek = kdf::derive(password, &salt, params)?;
    let wrapped_key = crypto::seal(&kek, key.as_bytes(), WRAP_AAD)?;
    LockConfig {
        mode,
        auto_lock_minutes,
        salt: salt.to_vec(),
        params: Some(params),
        wrapped_key,
    }
    .save(dir)?;
    match mode {
        // La clé ne doit plus être lisible sans le mot de passe.
        LockMode::Password => slot.forget(),
        LockMode::Biometric => slot.store(key),
        LockMode::None => Ok(()),
    }
}

/// Retire le verrouillage : la clé retourne dans le trousseau.
pub fn disable(dir: &Path, key: &MasterKey, slot: &dyn KeySlot) -> Result<()> {
    slot.store(key)?;
    match fs::remove_file(path(dir)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(VaultError::io(path(dir), e)),
    }
}

/// Change seulement le délai de verrouillage automatique.
pub fn set_auto_lock(dir: &Path, minutes: u32) -> Result<()> {
    let mut cfg = LockConfig::load(dir)?;
    cfg.auto_lock_minutes = minutes;
    cfg.save(dir)
}
