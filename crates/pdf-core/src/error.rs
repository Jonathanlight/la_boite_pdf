use std::path::PathBuf;

use serde::Serialize;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Erreur lisible par l'utilisateur. Chaque variante a un `code` stable, que
/// l'interface traduit ; le `Display` sert aux journaux et à la CLI.
///
/// Règle : aucune variante ne transporte de mot de passe ni de contenu de
/// document.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("impossible de lire ou d'écrire « {path} » : {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("« {path} » n'est pas un PDF valide ou est endommagé : {detail}")]
    MalformedPdf { path: PathBuf, detail: String },

    #[error("« {path} » est protégé par un mot de passe")]
    PasswordRequired { path: PathBuf },

    #[error("mot de passe incorrect pour « {path} »")]
    WrongPassword { path: PathBuf },

    #[error("options invalides : {0}")]
    InvalidOptions(String),

    #[error("plage de pages invalide « {input} » : {reason}")]
    InvalidPageRange { input: String, reason: String },

    #[error("la page {page} n'existe pas (le document en compte {count})")]
    PageOutOfRange { page: u32, count: u32 },

    #[error("outil inconnu : {0}")]
    UnknownTool(String),

    #[error("cet outil attend {expected}, {got} fichier(s) fourni(s)")]
    WrongInputCount { expected: &'static str, got: usize },

    #[error("composant absent : {0}")]
    MissingComponent(String),

    #[error("opération annulée")]
    Cancelled,

    /// Conversion PDF/A impossible au niveau demandé (liste des causes).
    #[error("conversion PDF/A impossible : {0}")]
    NotConformant(String),

    #[error("erreur interne : {0}")]
    Internal(String),
}

impl Error {
    /// Code stable, utilisé comme clé de traduction côté interface.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io { .. } => "io",
            Error::MalformedPdf { .. } => "malformed_pdf",
            Error::PasswordRequired { .. } => "password_required",
            Error::WrongPassword { .. } => "wrong_password",
            Error::InvalidOptions(_) => "invalid_options",
            Error::InvalidPageRange { .. } => "invalid_page_range",
            Error::PageOutOfRange { .. } => "page_out_of_range",
            Error::UnknownTool(_) => "unknown_tool",
            Error::WrongInputCount { .. } => "wrong_input_count",
            Error::MissingComponent(_) => "missing_component",
            Error::Cancelled => "cancelled",
            Error::NotConformant(_) => "not_conformant",
            Error::Internal(_) => "internal",
        }
    }

    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io {
            path: path.into(),
            source,
        }
    }

    /// Convertit une erreur lopdf survenue sur `path` en erreur lisible.
    pub fn from_lopdf(path: impl Into<PathBuf>, err: lopdf::Error) -> Self {
        let path = path.into();
        match err {
            lopdf::Error::InvalidPassword => Error::WrongPassword { path },
            lopdf::Error::IO(source) => Error::Io { path, source },
            other => Error::MalformedPdf {
                path,
                detail: other.to_string(),
            },
        }
    }
}

/// Forme sérialisée envoyée à l'interface et écrite par la CLI en `--json`.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub code: &'static str,
    pub message: String,
}

impl From<&Error> for ErrorPayload {
    fn from(e: &Error) -> Self {
        ErrorPayload {
            code: e.code(),
            message: e.to_string(),
        }
    }
}
