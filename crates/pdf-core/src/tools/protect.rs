//! Protéger (AES-256, permissions) et Déverrouiller (mot de passe connu,
//! sans force brute ni contournement), via qpdf.

use serde::{Deserialize, Serialize};

use super::common::{file_name, scratch_pdf};
use crate::document;
use crate::error::{Error, Result};
use crate::qpdf::{self, Permissions};
use crate::secret::Password;
use crate::tool::{Category, InputFile, InputMode, Produced, RunContext, Tool, ToolMeta};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProtectOptions {
    /// Mot de passe d'ouverture (vide : le document s'ouvre sans mot de
    /// passe, seules les permissions s'appliquent). Jamais sérialisé.
    #[serde(skip_serializing)]
    pub user_password: Option<Password>,
    /// Mot de passe propriétaire (droits complets). Jamais sérialisé.
    #[serde(skip_serializing)]
    pub owner_password: Option<Password>,
    pub permissions: Permissions,
}

pub struct Protect;

fn non_empty(p: &Option<Password>) -> Option<&str> {
    p.as_ref().map(Password::expose).filter(|s| !s.is_empty())
}

impl Tool for Protect {
    type Options = ProtectOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "protect",
            category: Category::Security,
            input_mode: InputMode::PerFile,
            accepts: super::images_to_pdf::PDF_OR_IMAGES,
            default_suffix: "_protege",
            path_options: &[],
        }
    }

    fn validate(&self, o: &ProtectOptions) -> Result<()> {
        let user = non_empty(&o.user_password);
        let owner = non_empty(&o.owner_password);
        if user.is_none() && owner.is_none() {
            return Err(Error::InvalidOptions(
                "indiquez au moins un mot de passe".into(),
            ));
        }
        if [user, owner]
            .iter()
            .flatten()
            .any(|p| p.chars().count() < 4 || p.contains('\n'))
        {
            return Err(Error::InvalidOptions(
                "mot de passe trop court (4 caractères minimum)".into(),
            ));
        }
        Ok(())
    }

    fn run(
        &self,
        inputs: &[InputFile],
        o: &ProtectOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let user = non_empty(&o.user_password).unwrap_or("");
        // Sans mot de passe propriétaire, on en tire un au hasard : sinon
        // n'importe qui pourrait lever les restrictions.
        let random_owner;
        let owner = match non_empty(&o.owner_password) {
            Some(p) => p,
            None => {
                random_owner = uuid::Uuid::new_v4().simple().to_string();
                &random_owner
            }
        };
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            // Vérifie l'ouverture (mot de passe d'origine compris).
            document::open(input)?;
            let dest = scratch_pdf(ctx);
            let run = qpdf::encrypt(
                &input.path,
                input.password.as_ref().map(Password::expose),
                &dest,
                user,
                owner,
                o.permissions,
            )?;
            let _ = run;
            out.push(Produced {
                path: dest,
                file_name: file_name(&input.path),
                warnings: vec![],
                report: None,
            });
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UnlockOptions {}

pub struct Unlock;

impl Tool for Unlock {
    type Options = UnlockOptions;

    fn meta(&self) -> ToolMeta {
        ToolMeta {
            id: "unlock",
            category: Category::Security,
            input_mode: InputMode::PerFile,
            accepts: &["pdf"],
            default_suffix: "_deverrouille",
            path_options: &[],
        }
    }

    fn run(
        &self,
        inputs: &[InputFile],
        _: &UnlockOptions,
        ctx: &RunContext<'_>,
    ) -> Result<Vec<Produced>> {
        let mut out = Vec::new();
        for input in inputs {
            ctx.cancel.check()?;
            let pdf = document::open(input)?;
            if !pdf.was_encrypted {
                return Err(Error::InvalidOptions("ce PDF n'est pas protégé".into()));
            }
            // Un PDF dont le mot de passe d'ouverture est vide (permissions
            // seules) se déverrouille sans mot de passe.
            let password = input.password.as_ref().map(Password::expose).unwrap_or("");
            let dest = scratch_pdf(ctx);
            qpdf::decrypt(&input.path, password, &dest)?;
            out.push(Produced {
                path: dest,
                file_name: file_name(&input.path),
                warnings: vec![],
                report: None,
            });
        }
        Ok(out)
    }
}
