//! Export et import de la bibliothèque dans un fichier chiffré par mot de
//! passe, pour une sauvegarde ou un transfert manuel vers une autre
//! machine.
//!
//! Format : `LBPX` | version (1) | sel (16) | mémoire, passes, parallélisme
//! (u32 LE ×3) | bloc chiffré (format de `crypto::seal`).

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto;
use crate::error::{Result, VaultError};
use crate::kdf::{self, KdfParams};
use crate::vault::{ItemMeta, Vault};

const MAGIC: &[u8; 4] = b"LBPX";
const VERSION: u8 = 1;
const AAD: &[u8] = b"laboitepdf:export:v1";
const HEADER: usize = 4 + 1 + 16 + 12;

#[derive(Serialize, Deserialize)]
struct Payload {
    items: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    meta: ItemMeta,
    content: String,
}

pub fn export(vault: &Vault, password: &str, params: KdfParams) -> Result<Vec<u8>> {
    if password.chars().count() < 6 {
        return Err(VaultError::WeakPassword);
    }
    let mut items = Vec::new();
    for meta in vault.list() {
        let content = vault.read(meta.id)?;
        items.push(Entry {
            meta: meta.clone(),
            content: B64.encode(content.as_slice()),
        });
    }
    let plain = Zeroizing::new(
        serde_json::to_vec(&Payload { items }).map_err(|e| VaultError::Index(e.to_string()))?,
    );
    let salt = kdf::random_salt();
    let kek = kdf::derive(password, &salt, params)?;
    let mut out = Vec::with_capacity(HEADER + plain.len() + 64);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    out.extend_from_slice(&salt);
    for v in [params.memory_kib, params.iterations, params.parallelism] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&crypto::seal(&kek, &plain, AAD)?);
    Ok(out)
}

/// Ajoute au coffre les éléments du fichier (avec de nouveaux
/// identifiants). Renvoie le nombre d'éléments importés.
pub fn import(vault: &mut Vault, data: &[u8], password: &str) -> Result<usize> {
    if data.len() < HEADER || &data[..4] != MAGIC {
        return Err(VaultError::Corrupted);
    }
    if data[4] != VERSION {
        return Err(VaultError::UnsupportedVersion(data[4]));
    }
    let salt = &data[5..21];
    let read_u32 = |i: usize| {
        data.get(i..i + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
            .ok_or(VaultError::Corrupted)
    };
    let params = KdfParams {
        memory_kib: read_u32(21)?,
        iterations: read_u32(25)?,
        parallelism: read_u32(29)?,
    };
    let kek = kdf::derive(password, salt, params)?;
    let plain = crypto::open(&kek, &data[HEADER..], AAD).map_err(|e| match e {
        VaultError::Crypto => VaultError::WrongPassword,
        other => other,
    })?;
    let payload: Payload = serde_json::from_slice(&plain).map_err(|_| VaultError::Corrupted)?;
    let mut count = 0;
    for entry in payload.items {
        let content = Zeroizing::new(
            B64.decode(entry.content)
                .map_err(|_| VaultError::Corrupted)?,
        );
        let meta = vault.add(entry.meta.kind, &entry.meta.name, &content)?;
        let (created, fav, attrs) = (entry.meta.created_at, entry.meta.favorite, entry.meta.attrs);
        vault.update_meta(meta.id, |m| {
            m.created_at = created;
            m.favorite = fav;
            m.attrs = attrs;
        })?;
        count += 1;
    }
    Ok(count)
}
