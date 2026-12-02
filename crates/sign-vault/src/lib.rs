//! Coffre local de La Boîte PDF : signatures manuscrites (SVG) et
//! certificats, chiffrés en AES-256-GCM avec une clé conservée dans le
//! trousseau du système. Rien n'est écrit en clair, rien n'est synchronisé.

pub mod crypto;
pub mod error;
pub mod export;
pub mod kdf;
pub mod keys;
pub mod lock;
pub mod vault;

pub use error::{Result, VaultError};
pub use keys::KeyProvider;
pub use vault::{ItemKind, ItemMeta, Vault};
