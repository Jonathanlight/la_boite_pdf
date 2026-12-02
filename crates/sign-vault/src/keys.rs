//! Origine de la clé maîtresse du coffre.

use crate::crypto::MasterKey;
use crate::error::Result;

pub trait KeyProvider: Send + Sync {
    /// Renvoie la clé existante, ou en crée une au premier lancement.
    fn load_or_create(&self) -> Result<MasterKey>;
}

/// Emplacement de clé en mémoire (tests).
#[derive(Default)]
pub struct MemorySlot(pub std::sync::Mutex<Option<[u8; 32]>>);

impl crate::lock::KeySlot for MemorySlot {
    fn store(&self, key: &MasterKey) -> Result<()> {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(*key.as_bytes());
        }
        Ok(())
    }
    fn forget(&self) -> Result<()> {
        if let Ok(mut slot) = self.0.lock() {
            *slot = None;
        }
        Ok(())
    }
}

/// Clé fixe fournie en mémoire (tests, coffre importé).
pub struct StaticKey(pub [u8; 32]);

impl KeyProvider for StaticKey {
    fn load_or_create(&self) -> Result<MasterKey> {
        MasterKey::from_bytes(&self.0)
    }
}

/// Clé conservée dans le trousseau du système : Keychain (macOS),
/// Credential Manager (Windows), Secret Service (Linux).
#[cfg(feature = "system-keyring")]
pub struct SystemKeyring {
    pub service: String,
    pub account: String,
}

#[cfg(feature = "system-keyring")]
impl SystemKeyring {
    pub fn new(service: impl Into<String>) -> Self {
        SystemKeyring {
            service: service.into(),
            account: "vault-master-key".into(),
        }
    }
}

#[cfg(feature = "system-keyring")]
impl SystemKeyring {
    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| crate::error::VaultError::Keyring(e.to_string()))
    }

    /// Clé présente dans le trousseau, sans en créer une.
    pub fn load_existing(&self) -> Result<Option<MasterKey>> {
        match self.entry()?.get_secret() {
            Ok(bytes) => MasterKey::from_bytes(&zeroize::Zeroizing::new(bytes)).map(Some),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(crate::error::VaultError::Keyring(e.to_string())),
        }
    }
}

#[cfg(feature = "system-keyring")]
impl crate::lock::KeySlot for SystemKeyring {
    fn store(&self, key: &MasterKey) -> Result<()> {
        self.entry()?
            .set_secret(key.as_bytes())
            .map_err(|e| crate::error::VaultError::Keyring(e.to_string()))
    }
    fn forget(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(crate::error::VaultError::Keyring(e.to_string())),
        }
    }
}

#[cfg(feature = "system-keyring")]
impl KeyProvider for SystemKeyring {
    fn load_or_create(&self) -> Result<MasterKey> {
        use crate::error::VaultError;

        let entry = keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| VaultError::Keyring(e.to_string()))?;
        match entry.get_secret() {
            Ok(bytes) => {
                let bytes = zeroize::Zeroizing::new(bytes);
                MasterKey::from_bytes(&bytes)
            }
            Err(keyring::Error::NoEntry) => {
                let key = MasterKey::generate();
                entry
                    .set_secret(key.as_bytes())
                    .map_err(|e| VaultError::Keyring(e.to_string()))?;
                tracing::info!("clé maîtresse du coffre créée dans le trousseau système");
                Ok(key)
            }
            Err(e) => Err(VaultError::Keyring(e.to_string())),
        }
    }
}
