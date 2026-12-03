//! Signature par certificat : import PKCS#12, certificat de test, signature
//! PAdES B-B et vérification. Le mot de passe d'un certificat est demandé à
//! chaque signature et n'est jamais conservé.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use pdf_core::output::{self, OutputSettings};
use pdf_core::pades::identity::{load_pkcs12, open_container, Container, Identity, FORMAT_PKCS12};
use pdf_core::pades::pdf::{
    certificate_info, sign_pdf, verify_pdf, CertSignOptions, CertificateInfo, SignatureReport,
};
use pdf_core::pades::selfsigned;
use pdf_core::{Error, InputFile, Produced};
use serde::{Deserialize, Serialize};
use sign_vault::{ItemKind, ItemMeta, VaultError};
use tauri::State;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::commands::CmdError;
use crate::grants::Grants;
use crate::state::AppState;
use crate::vault::VaultState;

type R<T> = Result<T, CmdError>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?
}

fn attrs_of(info: &CertificateInfo) -> serde_json::Map<String, serde_json::Value> {
    match serde_json::to_value(info) {
        Ok(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    }
}

fn store(vault: &VaultState, name: &str, container: &[u8], identity: &Identity) -> R<ItemMeta> {
    let info = certificate_info(&identity.cert);
    vault.with(|v| {
        let meta = v.add(ItemKind::Certificate, name, container)?;
        let attrs = attrs_of(&info);
        v.update_meta(meta.id, |m| m.attrs = attrs)?;
        v.meta(meta.id).cloned().ok_or(VaultError::NotFound)
    })
}

/// Importe un `.p12`/`.pfx`. Le mot de passe sert seulement à vérifier le
/// fichier ; il n'est pas conservé.
#[tauri::command]
pub async fn cert_import(
    vault: State<'_, Arc<VaultState>>,
    grants: State<'_, Arc<Grants>>,
    path: PathBuf,
    password: String,
) -> R<ItemMeta> {
    let vault = Arc::clone(&vault);
    let path = grants.check(&path)?;
    blocking(move || {
        let password = Zeroizing::new(password);
        let data = std::fs::read(&path).map_err(|e| CmdError::from(Error::io(&path, e)))?;
        let identity = load_pkcs12(&data, &password)?;
        let container = serde_json::to_vec(&Container {
            format: FORMAT_PKCS12.into(),
            data,
            certs: vec![],
        })
        .map_err(|e| CmdError::from(Error::Internal(e.to_string())))?;
        let name = certificate_info(&identity.cert).common_name;
        store(&vault, &name, &container, &identity)
    })
    .await
}

/// Crée un certificat auto-signé de test, protégé par `password`.
#[tauri::command]
pub async fn cert_create_test(
    vault: State<'_, Arc<VaultState>>,
    name: String,
    password: String,
) -> R<ItemMeta> {
    let vault = Arc::clone(&vault);
    blocking(move || {
        let password = Zeroizing::new(password);
        let container = selfsigned::generate(&name, &password)?;
        let identity = open_container(&container, &password)?;
        store(
            &vault,
            &format!("{} (test)", name.trim()),
            &container,
            &identity,
        )
    })
    .await
}

#[derive(Serialize)]
pub struct SignedOutput {
    path: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CertSignRequest {
    input: InputFile,
    item: Uuid,
    cert_password: String,
    options: CertSignOptions,
    output: OutputSettings,
}

/// Signe un PDF avec un certificat du coffre (PAdES B-B).
#[tauri::command]
pub async fn cert_sign(
    vault: State<'_, Arc<VaultState>>,
    grants: State<'_, Arc<Grants>>,
    app: State<'_, AppState>,
    request: CertSignRequest,
) -> R<SignedOutput> {
    let CertSignRequest {
        input,
        item,
        cert_password,
        mut options,
        output,
    } = request;
    crate::commands::check_placement_paths(&grants, &mut options.appearance)?;
    let vault = Arc::clone(&vault);
    let grants = Arc::clone(&grants);
    let path = grants.check(&input.path)?;
    if let Some(dir) = &output.dir {
        grants.check(dir)?;
    }
    let scratch = app.queue()?.workspace().to_path_buf();
    let origin = grants.origin_dir(&path);
    blocking(move || {
        let cert_password = Zeroizing::new(cert_password);
        let container = vault.with(|v| {
            if v.meta(item).map(|m| m.kind) != Some(ItemKind::Certificate) {
                return Err(VaultError::NotFound);
            }
            v.read(item)
        })?;
        let identity = open_container(&container, &cert_password)?;
        let bytes = std::fs::read(&path).map_err(|e| CmdError::from(Error::io(&path, e)))?;
        let signed = sign_pdf(&bytes, &identity, &options, SystemTime::now())?;
        let tmp = scratch.join(format!("{}.pdf", Uuid::new_v4()));
        std::fs::write(&tmp, signed).map_err(|e| CmdError::from(Error::io(&tmp, e)))?;
        let produced = Produced {
            path: tmp,
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "document.pdf".into()),
            warnings: vec![],
            report: None,
        };
        let source_dir = origin
            .or_else(|| path.parent().map(PathBuf::from))
            .unwrap_or_default();
        let dest = output::finalize(&produced, &output, "_signe", &source_dir)?;
        grants.grant([dest.clone()]);
        let _ = vault.with(|v| v.touch(item));
        Ok(SignedOutput { path: dest })
    })
    .await
}

/// Liste et vérifie les signatures numériques d'un PDF. Hors ligne : ni
/// horodatage ni révocation.
#[tauri::command]
pub async fn verify_signatures(
    grants: State<'_, Arc<Grants>>,
    input: InputFile,
) -> R<Vec<SignatureReport>> {
    let path = grants.check(&input.path)?;
    blocking(move || {
        let bytes = std::fs::read(&path).map_err(|e| CmdError::from(Error::io(&path, e)))?;
        Ok(verify_pdf(&bytes)?)
    })
    .await
}
