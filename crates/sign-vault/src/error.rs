use std::path::PathBuf;

pub type Result<T, E = VaultError> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum VaultError {
    #[error("accès au fichier « {path} » impossible : {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("trousseau système indisponible : {0}")]
    Keyring(String),

    #[error("clé du coffre invalide")]
    InvalidKey,

    /// Mauvaise clé ou fichier modifié : AES-GCM ne permet pas de
    /// distinguer les deux cas, et c'est voulu.
    #[error("déchiffrement impossible : clé incorrecte ou fichier altéré")]
    Crypto,

    #[error("fichier du coffre endommagé")]
    Corrupted,

    #[error("format de coffre non pris en charge (version {0})")]
    UnsupportedVersion(u8),

    #[error("élément introuvable dans le coffre")]
    NotFound,

    #[error("index du coffre illisible : {0}")]
    Index(String),
}

impl VaultError {
    pub fn code(&self) -> &'static str {
        match self {
            VaultError::Io { .. } => "vault_io",
            VaultError::Keyring(_) => "vault_keyring",
            VaultError::InvalidKey => "vault_invalid_key",
            VaultError::Crypto => "vault_crypto",
            VaultError::Corrupted => "vault_corrupted",
            VaultError::UnsupportedVersion(_) => "vault_version",
            VaultError::NotFound => "vault_not_found",
            VaultError::Index(_) => "vault_index",
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        VaultError::Io {
            path: path.into(),
            source,
        }
    }
}
